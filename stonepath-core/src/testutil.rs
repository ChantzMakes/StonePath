//! Shared builders for unit tests.

use crate::geom::{P2, P3, rect};
use crate::model::*;

pub fn tool6() -> Tool {
    Tool {
        id: 1,
        number: 1,
        name: "6mm flat (placeholder feeds)".into(),
        kind: ToolKind::FlatEndmill,
        diameter: 6.0,
        flute_length: 20.0,
        stickout: 30.0,
        feeds: Feeds {
            rpm: 10000.0,
            cut: 300.0,
            plunge: 100.0,
            ramp: 150.0,
        },
    }
}

pub fn common(refs: Vec<u32>, lead_r: f64) -> OpCommon {
    let lead = if lead_r > 0.0 {
        Lead::Arc {
            radius: lead_r,
            sweep: 90.0,
        }
    } else {
        Lead::None
    };
    OpCommon {
        id: 0,
        name: "contour".into(),
        tool_id: 1,
        enabled: true,
        heights: Heights {
            bottom: HeightRef::new(HeightFrom::ModelTop, -6.0),
            ..Heights::default()
        },
        passes: Passes {
            max_stepdown: 2.0,
            stepover: 0.0,
            stock_to_leave_wall: 0.0,
            stock_to_leave_floor: 0.0,
            finishing_passes: 0,
            finishing_stepover: 0.0,
            direction: CutDirection::Climb,
        },
        linking: Linking {
            lead_in: lead.clone(),
            lead_out: lead,
            ..Linking::default()
        },
        geometry_refs: refs,
        model_refs: Vec::new(),
    }
}

pub fn contour_op(refs: Vec<u32>, side: ContourSide, lead_r: f64) -> ContourOp {
    ContourOp {
        common: common(refs, lead_r),
        side,
        tabs: None,
        multiple_depths: true,
    }
}

/// 50×30 plate (profile 1) with a Ø10 hole at its center (profile 2), in
/// 60×40×8 stock whose top is the model top.
pub fn plate_project(ops: Vec<Operation>) -> Project {
    Project {
        setups: vec![Setup {
            name: "Setup 1".into(),
            wcs_origin: WcsOrigin::StockTopFrontLeft,
            wcs_point: None,
            stock: Stock {
                size: P3::new(60.0, 40.0, 8.0),
                min_corner: P3::new(-5.0, -5.0, -8.0),
            },
            post: PostConfig::default(),
            placement: None,
            operations: ops,
        }],
        tools: vec![tool6()],
        geometry: vec![
            Profile {
                source: Default::default(),
                z: 0.0,
                hole: None,
                id: 1,
                layer: "0".into(),
                shape: Shape::Polyline {
                    points: rect(0.0, 0.0, 50.0, 30.0),
                    closed: true,
                },
            },
            Profile {
                source: Default::default(),
                z: 0.0,
                hole: None,
                id: 2,
                layer: "0".into(),
                shape: Shape::Circle {
                    center: P2::new(25.0, 15.0),
                    radius: 5.0,
                },
            },
            Profile {
                source: Default::default(),
                z: 0.0,
                hole: None,
                id: 3,
                layer: "0".into(),
                shape: Shape::Polyline {
                    points: vec![P2::new(0.0, 40.0), P2::new(20.0, 40.0)],
                    closed: false,
                },
            },
        ],
        ..Project::default()
    }
}

/// 40×24 pocket (profile 1) with a Ø8 island at its center (profile 2), in
/// 50×34×10 stock whose top is the model top.
pub fn pocket_project(ops: Vec<Operation>) -> Project {
    let mut p = plate_project(ops);
    p.setups[0].stock = Stock {
        size: P3::new(50.0, 34.0, 10.0),
        min_corner: P3::new(-5.0, -5.0, -10.0),
    };
    p.geometry = vec![
        Profile {
            source: Default::default(),
            z: 0.0,
            hole: None,
            id: 1,
            layer: "0".into(),
            shape: Shape::Polyline {
                points: rect(0.0, 0.0, 40.0, 24.0),
                closed: true,
            },
        },
        Profile {
            source: Default::default(),
            z: 0.0,
            hole: None,
            id: 2,
            layer: "0".into(),
            shape: Shape::Circle {
                center: P2::new(20.0, 12.0),
                radius: 4.0,
            },
        },
    ];
    p
}

pub fn pocket_op(refs: Vec<u32>, ramp: Ramp) -> PocketOp {
    let mut c = common(refs, 0.0);
    c.name = "pocket".into();
    c.heights.bottom = HeightRef::new(HeightFrom::ModelTop, -4.0);
    c.passes.stepover = 2.4;
    c.linking.ramp = ramp;
    PocketOp {
        common: c,
        smoothing: false,
        min_ramp_dia: 1.0,
        rest_machining: false,
    }
}
