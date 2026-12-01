//! STEP import through OCCT (feature `step`, decision D46).
//!
//! The B-rep's faces and edges are numbered in OCCT's indexed-map order
//! (`TopExp::MapShapes`), which is stable for a given file. Each face is
//! triangulated for display and its triangles carry its number; each edge is
//! sampled into segments that carry its number. So a click on the display
//! mesh names a real B-rep face or edge.

use crate::mesh::{Bbox, ModelGeom, V3};
use crate::{ImportError, Imported, ModelInfo, ModelKind, content_hash, step_units};
use opencascade_sys::{
    b_rep, b_rep_adaptor, b_rep_mesh, gc_pnts, if_select, message, poly, step_control, top_abs,
    top_exp, top_loc, top_tools, topo_ds,
};
use stonepath_core::geom::tol::STEP_LINEAR_DEFLECTION;

/// Max angle between edge samples, radians. Edges only need to look right;
/// their chord error is bounded by `STEP_LINEAR_DEFLECTION` as well.
const EDGE_ANGULAR_DEFLECTION: f64 = 0.1;

fn unreadable(msg: &str) -> ImportError {
    ImportError::Unreadable(format!("This STEP file can't be read: {msg}."))
}

/// Read a STEP file. OCCT reads only from a path, so the bytes go to a
/// temporary file first.
pub fn import(
    name: &str,
    bytes: &[u8],
    stage: &dyn Fn(&'static str),
) -> Result<Imported, ImportError> {
    let dir = std::env::temp_dir().join("stonepath-step");
    std::fs::create_dir_all(&dir).map_err(|e| unreadable(&e.to_string()))?;
    let hash = content_hash(bytes);
    let path = dir.join(format!("{hash}-{}.step", std::process::id()));
    std::fs::write(&path, bytes).map_err(|e| unreadable(&e.to_string()))?;
    let r = import_path(&path, stage);
    let _ = std::fs::remove_file(&path);
    let (bbox, geom) = r?;
    let mesh = geom.display();
    Ok(Imported {
        info: ModelInfo {
            name: name.to_string(),
            hash,
            kind: ModelKind::Brep,
            units: step_units(&String::from_utf8_lossy(bytes)).to_string(),
            units_assumed: false,
            bbox: bbox.into(),
            face_count: mesh.face_count,
            edge_count: mesh.edge_count,
            triangle_count: mesh.triangle_count(),
        },
        mesh,
        geom,
    })
}

fn shapes(
    shape: &topo_ds::TopoDS_Shape,
    kind: top_abs::TopAbs_ShapeEnum,
) -> cxx::UniquePtr<top_tools::TopTools_IndexedMapOfShape> {
    let mut map = top_tools::new_indexed_map_of_shape();
    top_exp::TopExp::MapShapes(shape, kind, map.pin_mut());
    map
}

fn import_path(
    path: &std::path::Path,
    stage: &dyn Fn(&'static str),
) -> Result<(Bbox, ModelGeom), ImportError> {
    let mut reader = step_control::STEPControl_Reader_new();
    let status = step_control::read_step(reader.pin_mut(), path.to_string_lossy().to_string());
    if status != if_select::IFSelect_ReturnStatus::IFSelect_RetDone {
        return Err(unreadable("it is not a valid STEP file"));
    }
    reader
        .pin_mut()
        .TransferRoots(&message::Message_ProgressRange_new());
    let shape = step_control::one_shape_step(&reader);
    if shape.IsNull() || shapes(&shape, top_abs::TopAbs_ShapeEnum::TopAbs_SOLID).Extent() == 0 {
        return Err(ImportError::NoSolids);
    }

    stage("Triangulating");
    let mesher = b_rep_mesh::IncrementalMesh_new(&shape, STEP_LINEAR_DEFLECTION);
    if !mesher.IsDone() {
        return Err(unreadable("OCCT could not triangulate it"));
    }

    stage("Finding faces and edges");
    // Faces: their triangulations, in map order.
    let faces = shapes(&shape, top_abs::TopAbs_ShapeEnum::TopAbs_FACE);
    let mut pos: Vec<V3> = Vec::new();
    let mut tris: Vec<[u32; 3]> = Vec::new();
    let mut tri_face: Vec<u32> = Vec::new();
    for i in 1..=faces.Extent() {
        let face = topo_ds::TopoDS::Face(faces.FindKey(i));
        let mut loc = top_loc::Location_new();
        let handle = b_rep::BRep_Tool_Triangulation(face, loc.pin_mut());
        if handle.IsNull() {
            continue;
        }
        let Ok(t) = poly::Handle_Poly_Triangulation_Get(&handle) else {
            continue;
        };
        let trsf = top_loc::TopLoc_Location_Transformation(&loc);
        let base = pos.len() as u32;
        for n in 1..=t.NbNodes() {
            let mut p = poly::Poly_Triangulation_Node(t, n);
            p.pin_mut().Transform(&trsf);
            pos.push([p.X(), p.Y(), p.Z()]);
        }
        let reversed = face.Orientation() == top_abs::TopAbs_Orientation::TopAbs_REVERSED;
        for k in 1..=t.NbTriangles() {
            let tri = t.Triangle(k);
            let v = [tri.Value(1), tri.Value(2), tri.Value(3)].map(|x| base + x as u32 - 1);
            tris.push(if reversed { [v[0], v[2], v[1]] } else { v });
            tri_face.push((i - 1) as u32);
        }
    }
    if tris.is_empty() {
        return Err(ImportError::Empty);
    }

    // Edges: sampled curves, in map order.
    let edges = shapes(&shape, top_abs::TopAbs_ShapeEnum::TopAbs_EDGE);
    let mut segs: Vec<([V3; 2], u32)> = Vec::new();
    for i in 1..=edges.Extent() {
        let edge = topo_ds::TopoDS::Edge(edges.FindKey(i));
        let curve = b_rep_adaptor::BRepAdaptor_Curve_new(edge);
        let a = gc_pnts::TangentialDeflection_new(
            &curve,
            EDGE_ANGULAR_DEFLECTION,
            STEP_LINEAR_DEFLECTION,
        );
        let pts: Vec<V3> = (1..=a.NbPoints())
            .map(|k| {
                let p = gc_pnts::GCPnts_TangentialDeflection_Value(&a, k);
                [p.X(), p.Y(), p.Z()]
            })
            .collect();
        for w in pts.windows(2) {
            if w[0] != w[1] {
                segs.push(([w[0], w[1]], (i - 1) as u32));
            }
        }
    }

    let bbox =
        Bbox::of(tris.iter().flatten().map(|&v| pos[v as usize])).ok_or(ImportError::Empty)?;
    Ok((
        bbox,
        ModelGeom {
            pos,
            tris,
            tri_face,
            face_count: faces.Extent() as u32,
            edges: segs,
            edge_count: edges.Extent() as u32,
        },
    ))
}
