//! M0 acceptance: projects round-trip through JSON without loss.

use stonepath_core::geom::{P2, P3};
use stonepath_core::model::*;
use stonepath_core::{ProjectError, project_from_json, project_to_json};

fn roundtrip(p: &Project) -> Project {
    let json = project_to_json(p);
    let back = project_from_json(&json).expect("parse back");
    assert_eq!(&back, p, "round-trip changed the project:\n{json}");
    // Serializing again must be byte-identical (stable output for diffs).
    assert_eq!(project_to_json(&back), json);
    back
}

fn common(name: &str) -> OpCommon {
    OpCommon {
        id: 0,
        name: name.into(),
        tool_id: 1,
        enabled: true,
        heights: Heights {
            bottom: HeightRef::new(HeightFrom::ModelTop, -6.0),
            ..Heights::default()
        },
        passes: Passes {
            max_stepdown: 2.0,
            stepover: 2.4,
            stock_to_leave_wall: 0.0,
            stock_to_leave_floor: 0.0,
            finishing_passes: 1,
            finishing_stepover: 0.2,
            direction: CutDirection::Climb,
        },
        linking: Linking {
            lead_in: Lead::Arc {
                radius: 2.0,
                sweep: 90.0,
            },
            lead_out: Lead::Line { len: 1.0 },
            ramp: Ramp::Helix {
                dia: 4.0,
                angle: 2.0,
            },
            stay_down_distance: 5.0,
        },
        geometry_refs: vec![1, 2],
        model_refs: Vec::new(),
    }
}

/// One of every variant, so a serde mistake anywhere shows up here.
fn full_project() -> Project {
    let ops = vec![
        Operation::Face(FaceOp {
            common: common("face"),
            pattern: FacePattern::Raster,
            overhang: 3.0,
            angle: 0.0,
        }),
        Operation::Contour2D(ContourOp {
            common: common("contour"),
            side: ContourSide::Outside,
            tabs: Some(Tabs {
                placement: TabPlacement::Count { count: 4 },
                width: 5.0,
                height: 1.5,
                shape: TabShape::Rectangular,
            }),
            multiple_depths: true,
        }),
        Operation::Pocket2D(PocketOp {
            common: common("pocket"),
            smoothing: true,
            min_ramp_dia: 1.0,
            rest_machining: true,
        }),
        Operation::Drill(DrillOp {
            common: common("drill"),
            diameter_filter: Some(DiameterRange { min: 3.0, max: 6.5 }),
            cycle: DrillCycle::Peck { q: 1.5 },
            dwell: 0.25,
            canned_cycles: false,
        }),
        Operation::Bore(BoreOp {
            common: common("bore"),
            pitch: 1.0,
            finishing_pass: true,
        }),
        Operation::Slot(SlotOp {
            common: common("slot"),
        }),
        Operation::Trace(TraceOp {
            common: common("trace"),
        }),
        Operation::Engrave(EngraveOp {
            common: common("engrave"),
            target: EngraveTarget::Width { width: 1.2 },
        }),
        Operation::Chamfer2D(ChamferOp {
            common: common("chamfer"),
            chamfer_width: 0.5,
            tip_offset: 0.2,
        }),
        Operation::Adaptive2D(AdaptiveOp {
            common: common("adaptive"),
            optimal_load: 0.6,
            min_cutting_radius: 0.5,
        }),
    ];

    let tool = |id, kind| Tool {
        id,
        number: id,
        name: format!("T{id}"),
        kind,
        diameter: 6.0,
        flute_length: 20.0,
        stickout: 30.0,
        feeds: Feeds {
            rpm: 18000.0,
            cut: 800.0,
            plunge: 200.0,
            ramp: 400.0,
        },
    };

    Project {
        format_version: PROJECT_FORMAT_VERSION,
        units: Units::Inch,
        // A STEP block on its front face, with a picked WCS point.
        models: vec![ModelRef {
            id: 1,
            name: "block.step".into(),
            path: "C:/parts/block.step".into(),
            hash: "0123456789abcdef".into(),
            kind: ModelKind::Brep,
            units: "mm".into(),
            units_assumed: false,
            bbox: Box3 {
                min: P3::new(0.0, 0.0, 0.0),
                max: P3::new(80.0, 50.0, 20.0),
            },
            visible: true,
        }],
        setups: vec![Setup {
            name: "Setup 1".into(),
            wcs_origin: WcsOrigin::Point,
            wcs_point: Some(P3::new(1.5, -2.25, 0.0)),
            placement: Some(ModelPlacement {
                model_id: 1,
                orientation: Orientation::Face {
                    face: 7,
                    normal: P3::new(0.0, -1.0, 0.0),
                },
                transform: [
                    1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -50.0,
                    1.0,
                ],
                model_box: Box3 {
                    min: P3::new(0.0, 0.0, -50.0),
                    max: P3::new(80.0, 20.0, 0.0),
                },
                stock: StockMode::Fixed {
                    size: P3::new(60.0, 40.0, 12.0),
                    offset: P3::new(2.0, 2.0, 1.0),
                },
            }),
            stock: Stock {
                size: P3::new(60.0, 40.0, 12.0),
                min_corner: P3::new(-5.0, -5.0, -12.0),
            },
            post: PostConfig {
                kind: PostKind::StoneSender,
                spin_up_secs: 4.0,
                ..PostConfig::default()
            },
            operations: ops,
        }],
        tools: vec![
            tool(1, ToolKind::FlatEndmill),
            tool(2, ToolKind::BallEndmill),
            tool(3, ToolKind::Chamfer { angle: 90.0 }),
            tool(4, ToolKind::Drill { point_angle: 118.0 }),
            tool(
                5,
                ToolKind::VBit {
                    angle: 60.0,
                    tip_dia: 0.1,
                },
            ),
        ],
        geometry: vec![
            Profile {
                source: Default::default(),
                z: 0.0,
                hole: None,
                id: 1,
                layer: "OUTLINE".into(),
                shape: Shape::Polyline {
                    points: vec![
                        P2::new(0.0, 0.0),
                        P2::new(50.0, 0.0),
                        P2::new(50.0, 30.0),
                        P2::new(0.0, 30.0),
                    ],
                    closed: true,
                },
            },
            Profile {
                source: Default::default(),
                z: 0.0,
                hole: None,
                id: 2,
                layer: "HOLES".into(),
                shape: Shape::Circle {
                    center: P2::new(25.0, 15.0),
                    radius: 5.0,
                },
            },
        ],
        machine: Some(Machine {
            rapid_xy: 5000.0,
            rapid_z: 1000.0,
            accel_xy: 500.0,
            accel_z: 200.0,
            junction_deviation: 0.01,
            tool_change_secs: 30.0,
            envelope: Some([400.0, 400.0, 80.0]),
            profile: Some("Test router".into()),
        }),
    }
}

#[test]
fn empty_project_round_trips() {
    let p = roundtrip(&Project::default());
    assert!(p.setups.is_empty() && p.tools.is_empty() && p.geometry.is_empty());
}

#[test]
fn full_project_round_trips() {
    let mut full = full_project();
    full.assign_op_ids();
    let p = roundtrip(&full);
    assert_eq!(p.setups[0].operations.len(), 10);
    assert_eq!(p.models[0].kind, ModelKind::Brep);
    assert!(matches!(
        p.setups[0].placement.as_ref().unwrap().orientation,
        Orientation::Face { face: 7, .. }
    ));
}

#[test]
fn operations_get_unique_ids_on_load() {
    // Files from before operation ids (M1–M7) have none: numbered in order.
    let mut old = full_project();
    let json = project_to_json(&old);
    assert!(!json.contains("\"id\": 0"), "id 0 is not written");
    let p = project_from_json(&json).unwrap();
    let ids: Vec<u32> = p.setups[0]
        .operations
        .iter()
        .map(|o| o.common().id)
        .collect();
    assert_eq!(ids, (1..=10).collect::<Vec<_>>());
    // Ids already set are kept; repeats and gaps get the next free numbers.
    let ops = &mut old.setups[0].operations;
    ops[0].common_mut().id = 7;
    ops[1].common_mut().id = 7;
    ops[2].common_mut().id = 40;
    old.assign_op_ids();
    let ids: Vec<u32> = old.setups[0]
        .operations
        .iter()
        .map(|o| o.common().id)
        .collect();
    assert_eq!(&ids[..4], &[7, 41, 40, 42]);
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len());
    assert_eq!(
        old.find_op(40).map(|(s, o)| (s, o.common().name.clone())),
        Some((0, ids_name(&old, 2)))
    );
}

fn ids_name(p: &Project, i: usize) -> String {
    p.setups[0].operations[i].common().name.clone()
}

#[test]
fn minimal_hand_written_json_uses_defaults() {
    let p = project_from_json(r#"{ "format_version": 1, "units": "Mm" }"#).unwrap();
    assert_eq!(p, Project::default());
}

#[test]
fn enabled_defaults_to_true() {
    let mut v: serde_json::Value = serde_json::from_str(&project_to_json(&full_project())).unwrap();
    v["setups"][0]["operations"][0]
        .as_object_mut()
        .unwrap()
        .remove("enabled");
    let p = project_from_json(&v.to_string()).unwrap();
    assert!(p.setups[0].operations[0].common().enabled);
}

#[test]
fn newer_format_version_is_rejected() {
    let err = project_from_json(r#"{ "format_version": 999, "units": "Mm" }"#).unwrap_err();
    assert!(matches!(err, ProjectError::Version { found: 999, .. }));
}

#[test]
fn sample_fixture_parses() {
    let s = include_str!("fixtures/m0_sample.stonepath.json");
    let p = project_from_json(s).unwrap();
    roundtrip(&p);
    assert_eq!(p.setups[0].operations[0].common().name, "Outer contour");
}
