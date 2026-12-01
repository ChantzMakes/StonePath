//! 3D model import for StonePath (M2 redesign, step 3).
//!
//! STL, OBJ and 3MF are read in pure Rust; STEP goes through OCCT behind the
//! `step` cargo feature (decision D46). Every import gives a [`ModelInfo`]
//! and a [`DisplayMesh`] in millimetres: triangles with a face id each and
//! edge segments with an edge id each, so a click in the viewport names a
//! real face or edge.
//!
//! Kept out of `stonepath-core`, which stays free of file formats and C++.

pub mod derive;
pub mod formats;
pub mod mesh;
#[cfg(feature = "step")]
pub mod step;

pub use mesh::{Bbox, DisplayMesh, ModelGeom, TriMesh};
use serde::{Deserialize, Serialize};
use stonepath_core::geom::P3;
pub use stonepath_core::model::{Box3, ModelKind};

impl From<Bbox> for Box3 {
    fn from(b: Bbox) -> Box3 {
        let p = |v: [f64; 3]| P3::new(v[0], v[1], v[2]);
        Box3 {
            min: p(b.min),
            max: p(b.max),
        }
    }
}

/// Units for files that don't say (STL, OBJ). The user picks on import.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AssumeUnits {
    Mm,
    Inch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo {
    /// File name, for the tree.
    pub name: String,
    /// Content hash of the file (FNV-1a 64, hex): tells a changed file apart.
    pub hash: String,
    pub kind: ModelKind,
    /// The file's units ("mm", "inch", …). Geometry is always converted to mm.
    pub units: String,
    /// The file doesn't state its units: `units` is what the user assumed.
    pub units_assumed: bool,
    pub bbox: Box3,
    pub face_count: u32,
    pub edge_count: u32,
    pub triangle_count: u32,
}

pub struct Imported {
    pub info: ModelInfo,
    pub mesh: DisplayMesh,
    /// The geometry the display mesh was built from, for deriving machining
    /// geometry ([`derive`]).
    pub geom: ModelGeom,
}

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("StonePath can't import .{0} files. Use STL, OBJ, 3MF or STEP.")]
    Unsupported(String),
    #[error("{0}")]
    Unreadable(String),
    #[error("This file has no triangles. Export the part as a closed solid and try again.")]
    Empty,
    #[error("This STEP file has no solid bodies. Export it as a solid and try again.")]
    NoSolids,
    #[error(
        "This build of StonePath can't read STEP files (it was built without the `step` feature). Export the part as STL or 3MF instead."
    )]
    StepNotBuilt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Stl,
    Obj,
    ThreeMf,
    Step,
}

impl Format {
    /// From the file name's extension.
    pub fn of(name: &str) -> Result<Format, ImportError> {
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        Ok(match ext.as_str() {
            "stl" => Format::Stl,
            "obj" => Format::Obj,
            "3mf" => Format::ThreeMf,
            "step" | "stp" => Format::Step,
            _ => return Err(ImportError::Unsupported(ext)),
        })
    }
}

/// FNV-1a 64 of the file, as 16 hex digits.
pub fn content_hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Import a model file. `name` gives the format (its extension); `assume`
/// is used only for formats with no units (STL, OBJ).
pub fn import(name: &str, bytes: &[u8], assume: AssumeUnits) -> Result<Imported, ImportError> {
    import_with_progress(name, bytes, assume, &|_| {})
}

/// [`import`], telling `stage` what it is doing ("Reading the file", …) so
/// a long import can show it.
pub fn import_with_progress(
    name: &str,
    bytes: &[u8],
    assume: AssumeUnits,
    stage: &dyn Fn(&'static str),
) -> Result<Imported, ImportError> {
    let format = Format::of(name)?;
    stage("Reading the file");
    let (mut mesh, units, assumed) = match format {
        Format::Step => return import_step(name, bytes, stage),
        Format::Stl | Format::Obj => {
            let mut m = if format == Format::Stl {
                formats::stl(bytes)?
            } else {
                formats::obj(bytes)?
            };
            let (u, k) = match assume {
                AssumeUnits::Mm => ("mm", 1.0),
                AssumeUnits::Inch => ("inch", 25.4),
            };
            m.scale(k);
            (m, u, true)
        }
        Format::ThreeMf => {
            let f = formats::three_mf(bytes)?;
            let mut m = f.mesh;
            m.scale(f.mm_per_unit);
            (m, f.unit, false)
        }
    };
    stage("Finding faces and edges");
    mesh.weld();
    let bbox = mesh.bbox().ok_or(ImportError::Empty)?;
    let geom = mesh::geom_from_mesh(&mesh);
    let display = geom.display();
    Ok(Imported {
        info: ModelInfo {
            name: name.to_string(),
            hash: content_hash(bytes),
            kind: ModelKind::Mesh,
            units: units.to_string(),
            units_assumed: assumed,
            bbox: bbox.into(),
            face_count: display.face_count,
            edge_count: display.edge_count,
            triangle_count: display.triangle_count(),
        },
        mesh: display,
        geom,
    })
}

#[cfg(feature = "step")]
fn import_step(
    name: &str,
    bytes: &[u8],
    stage: &dyn Fn(&'static str),
) -> Result<Imported, ImportError> {
    step::import(name, bytes, stage)
}

#[cfg(not(feature = "step"))]
fn import_step(_: &str, _: &[u8], _: &dyn Fn(&'static str)) -> Result<Imported, ImportError> {
    Err(ImportError::StepNotBuilt)
}

/// The length unit a STEP file declares. OCCT converts its geometry to mm
/// whatever it is; this is only reported to the user.
pub fn step_units(text: &str) -> &'static str {
    let t = text.to_ascii_uppercase().replace(' ', "");
    if t.contains("CONVERSION_BASED_UNIT('INCH'") {
        "inch"
    } else if t.contains("CONVERSION_BASED_UNIT('FOOT'") {
        "ft"
    } else if t.contains("SI_UNIT(.CENTI.,.METRE.)") {
        "cm"
    } else if t.contains("SI_UNIT(.MICRO.,.METRE.)") {
        "µm"
    } else if t.contains("SI_UNIT($,.METRE.)") {
        "m"
    } else {
        "mm"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_come_from_the_extension() {
        assert_eq!(Format::of("Part.STL").unwrap(), Format::Stl);
        assert_eq!(Format::of("a.b.stp").unwrap(), Format::Step);
        let e = Format::of("part.dwg").unwrap_err().to_string();
        assert_eq!(
            e,
            "StonePath can't import .dwg files. Use STL, OBJ, 3MF or STEP."
        );
    }

    #[test]
    fn step_units_are_read_from_the_header() {
        assert_eq!(
            step_units("#9=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));"),
            "mm"
        );
        assert_eq!(
            step_units("#9=(CONVERSION_BASED_UNIT('INCH',#8)LENGTH_UNIT()NAMED_UNIT(#7));"),
            "inch"
        );
    }

    #[test]
    fn obj_with_quads_is_triangulated_and_assumed_inch_is_scaled() {
        let obj = b"v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\n\
            f 1 4 3 2\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";
        let m = import("cube.obj", obj, AssumeUnits::Inch).unwrap();
        assert_eq!(m.info.units, "inch");
        assert!(m.info.units_assumed);
        assert_eq!(m.info.bbox.max, P3::new(25.4, 25.4, 25.4));
        assert_eq!(m.info.face_count, 6);
        assert_eq!(m.info.edge_count, 12);
        assert_eq!(m.info.triangle_count, 12);
    }

    #[test]
    fn unreadable_files_say_so() {
        let e = import("x.3mf", b"not a zip", AssumeUnits::Mm)
            .err()
            .unwrap()
            .to_string();
        assert!(e.starts_with("This is not a 3MF package"), "{e}");
        let e = import("x.stl", b"", AssumeUnits::Mm)
            .err()
            .unwrap()
            .to_string();
        assert!(
            e.starts_with("This is not a valid STL file")
                || e.starts_with("This file has no triangles"),
            "{e}"
        );
    }
}
