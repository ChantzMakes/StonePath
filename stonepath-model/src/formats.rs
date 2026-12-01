//! Triangle-mesh file formats: STL (binary and ASCII), OBJ and 3MF.
//! Each returns the mesh in the file's own units.

use crate::ImportError;
use crate::mesh::{TriMesh, V3};
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;
use std::io::{Cursor, Read};

pub fn stl(bytes: &[u8]) -> Result<TriMesh, ImportError> {
    let m = stl_io::read_stl(&mut Cursor::new(bytes))
        .map_err(|e| ImportError::Unreadable(format!("This is not a valid STL file ({e}).")))?;
    Ok(TriMesh {
        pos: m.vertices.iter().map(|v| v.0.map(f64::from)).collect(),
        tris: m
            .faces
            .iter()
            .map(|f| f.vertices.map(|i| i as u32))
            .collect(),
    })
}

pub fn obj(bytes: &[u8]) -> Result<TriMesh, ImportError> {
    let opts = tobj::LoadOptions {
        triangulate: true,
        single_index: true,
        ..Default::default()
    };
    // Materials are not used: never read a .mtl file.
    let (models, _) = tobj::load_obj_buf(&mut Cursor::new(bytes), &opts, |_| {
        Err(tobj::LoadError::OpenFileFailed)
    })
    .map_err(|e| ImportError::Unreadable(format!("This is not a valid OBJ file ({e}).")))?;
    let mut m = TriMesh::default();
    for model in models {
        let base = m.pos.len() as u32;
        let p = &model.mesh.positions;
        m.pos.extend(
            p.chunks_exact(3)
                .map(|c| [f64::from(c[0]), f64::from(c[1]), f64::from(c[2])]),
        );
        m.tris.extend(
            model
                .mesh
                .indices
                .chunks_exact(3)
                .map(|c| [base + c[0], base + c[1], base + c[2]]),
        );
    }
    Ok(m)
}

/// A 3MF mesh, its unit's short name and the unit's size in mm.
pub struct ThreeMf {
    pub mesh: TriMesh,
    pub unit: &'static str,
    pub mm_per_unit: f64,
}

/// 3MF unit names (3MF core spec, `unit` on `<model>`), short names and
/// sizes in mm.
const UNITS_3MF: [(&str, &str, f64); 6] = [
    ("micron", "µm", 0.001),
    ("millimeter", "mm", 1.0),
    ("centimeter", "cm", 10.0),
    ("inch", "inch", 25.4),
    ("foot", "ft", 304.8),
    ("meter", "m", 1000.0),
];

/// 3MF's 4×3 affine transform, row-vector convention: p' = [x y z 1] · M.
type Affine = [f64; 12];
const IDENTITY: Affine = [1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0.];

fn apply(m: &Affine, p: V3) -> V3 {
    [
        p[0] * m[0] + p[1] * m[3] + p[2] * m[6] + m[9],
        p[0] * m[1] + p[1] * m[4] + p[2] * m[7] + m[10],
        p[0] * m[2] + p[1] * m[5] + p[2] * m[8] + m[11],
    ]
}

/// `a` applied first, then `b`.
fn compose(a: &Affine, b: &Affine) -> Affine {
    let mut r = [0.0; 12];
    for row in 0..4 {
        let w = if row == 3 { 1.0 } else { 0.0 };
        for col in 0..3 {
            r[row * 3 + col] = a[row * 3] * b[col]
                + a[row * 3 + 1] * b[3 + col]
                + a[row * 3 + 2] * b[6 + col]
                + w * b[9 + col];
        }
    }
    r
}

#[derive(Default)]
struct Object {
    pos: Vec<V3>,
    tris: Vec<[u32; 3]>,
    components: Vec<(String, Affine)>,
}

fn attrs(e: &BytesStart) -> HashMap<String, String> {
    e.attributes()
        .flatten()
        .map(|a| {
            let k = a.key.local_name().as_ref().to_string();
            let v = a
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_default();
            (k, v)
        })
        .collect()
}

fn bad(msg: impl std::fmt::Display) -> ImportError {
    ImportError::Unreadable(format!("This 3MF file can't be read: {msg}."))
}

fn num(a: &HashMap<String, String>, k: &str) -> Result<f64, ImportError> {
    a.get(k)
        .and_then(|v| v.trim().parse().ok())
        .ok_or_else(|| bad(format!("bad or missing `{k}`")))
}

fn transform(a: &HashMap<String, String>) -> Result<Affine, ImportError> {
    let Some(t) = a.get("transform") else {
        return Ok(IDENTITY);
    };
    let v: Vec<f64> = t
        .split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect();
    v.try_into()
        .map_err(|_| bad("a transform needs 12 numbers"))
}

/// The model part named by the package relationships (usually 3D/3dmodel.model).
fn model_part(zip: &mut zip::ZipArchive<Cursor<&[u8]>>) -> String {
    let mut rels = String::new();
    if let Ok(mut f) = zip.by_name("_rels/.rels") {
        let _ = f.read_to_string(&mut rels);
    }
    let mut r = quick_xml::Reader::from_str(&rels);
    loop {
        match r.read_event() {
            Ok(Event::Empty(e) | Event::Start(e)) if e.local_name().as_ref() == "Relationship" => {
                let a = attrs(&e);
                if a.get("Type").is_some_and(|t| t.ends_with("/3dmodel"))
                    && let Some(t) = a.get("Target")
                {
                    return t.trim_start_matches('/').to_string();
                }
            }
            Ok(Event::Eof) | Err(_) => return "3D/3dmodel.model".into(),
            _ => {}
        }
    }
}

fn place(
    objects: &HashMap<String, Object>,
    id: &str,
    m: &Affine,
    out: &mut TriMesh,
    depth: u32,
) -> Result<(), ImportError> {
    let o = objects
        .get(id)
        .ok_or_else(|| bad(format!("object {id} is missing")))?;
    if depth > 16 {
        return Err(bad("its components nest too deep"));
    }
    let base = out.pos.len() as u32;
    let n = o.pos.len() as u32;
    if o.tris.iter().flatten().any(|&v| v >= n) {
        return Err(bad(format!(
            "object {id} has a triangle with a bad vertex index"
        )));
    }
    out.pos.extend(o.pos.iter().map(|&p| apply(m, p)));
    out.tris.extend(o.tris.iter().map(|t| t.map(|v| base + v)));
    for (c, t) in &o.components {
        place(objects, c, &compose(t, m), out, depth + 1)?;
    }
    Ok(())
}

pub fn three_mf(bytes: &[u8]) -> Result<ThreeMf, ImportError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| ImportError::Unreadable(format!("This is not a 3MF package ({e}).")))?;
    let part = model_part(&mut zip);
    let mut xml = String::new();
    zip.by_name(&part)
        .map_err(|_| bad(format!("the package has no {part}")))?
        .read_to_string(&mut xml)
        .map_err(bad)?;

    let mut unit = ("mm", 1.0);
    let mut objects: HashMap<String, Object> = HashMap::new();
    let mut items: Vec<(String, Affine)> = Vec::new();
    let mut current: Option<String> = None;
    let mut r = quick_xml::Reader::from_str(&xml);
    loop {
        let ev = r.read_event().map_err(|e| bad(format!("bad XML ({e})")))?;
        let (e, empty) = match &ev {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(e) => {
                if e.local_name().as_ref() == "object" {
                    current = None;
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        let a = attrs(e);
        match e.local_name().as_ref() {
            "model" => {
                let name = a.get("unit").map(String::as_str).unwrap_or("millimeter");
                let u = UNITS_3MF
                    .iter()
                    .find(|u| u.0 == name)
                    .ok_or_else(|| bad(format!("unknown unit \"{name}\"")))?;
                unit = (u.1, u.2);
            }
            "object" => {
                let id = a.get("id").cloned().unwrap_or_default();
                objects.entry(id.clone()).or_default();
                if !empty {
                    current = Some(id);
                }
            }
            "vertex" => {
                if let Some(o) = current.as_ref().and_then(|c| objects.get_mut(c)) {
                    o.pos.push([num(&a, "x")?, num(&a, "y")?, num(&a, "z")?]);
                }
            }
            "triangle" => {
                if let Some(o) = current.as_ref().and_then(|c| objects.get_mut(c)) {
                    let v = |k| num(&a, k).map(|x| x as u32);
                    o.tris.push([v("v1")?, v("v2")?, v("v3")?]);
                }
            }
            "component" => {
                if let Some(o) = current.as_ref().and_then(|c| objects.get_mut(c)) {
                    let id = a.get("objectid").cloned().unwrap_or_default();
                    o.components.push((id, transform(&a)?));
                }
            }
            "item" => {
                let id = a.get("objectid").cloned().unwrap_or_default();
                items.push((id, transform(&a)?));
            }
            _ => {}
        }
    }

    let mut mesh = TriMesh::default();
    for (id, t) in &items {
        place(&objects, id, t, &mut mesh, 0)?;
    }
    Ok(ThreeMf {
        mesh,
        unit: unit.0,
        mm_per_unit: unit.1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_applies_the_first_transform_first() {
        // Scale by 2, then move +10 in X.
        let s: Affine = [2., 0., 0., 0., 2., 0., 0., 0., 2., 0., 0., 0.];
        let t: Affine = [1., 0., 0., 0., 1., 0., 0., 0., 1., 10., 0., 0.];
        assert_eq!(apply(&compose(&s, &t), [1., 1., 1.]), [12., 2., 2.]);
        assert_eq!(apply(&compose(&t, &s), [1., 1., 1.]), [22., 2., 2.]);
    }
}
