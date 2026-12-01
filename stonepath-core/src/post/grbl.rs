//! GRBL 1.1 post, plain or for StoneSender.
//!
//! - G21 / G90 / G94 / G17, G54. Arcs as G2/G3 with incremental I/J.
//! - Rapids are never diagonal in Z: Z first when going up, XY first when
//!   going down (the validator assumes exactly this).
//! - Plain: GRBL has no tool changer, so tool changes are `M5`, a comment and
//!   `M0`.
//! - StoneSender (decision D41): `;stonesender` header records (job, stock,
//!   tools, operations) that StoneSender reads for its simulation, checks and
//!   job display; the first tool is `Tn` (already in the spindle), later
//!   tools `M5` + `Tn M6`. StoneSender stops before each M6, guides the
//!   change (re-probing Z) and never sends M6 to the controller.
//! - Optional `G4` pause after each spindle start (`spin_up_secs`).

use super::LineMoves;
use super::{Post, PostError, clean_text, fmt_fixed, fmt_trim, sanitize_comment};
use crate::cam::wcs_origin;
use crate::geom::P3;
use crate::model::{Setup, Tool, ToolKind, WcsOrigin};
use crate::toolpath::{Seg, Toolpath};
use serde_json::{Value, json};

pub struct Grbl {
    /// Write StoneSender's header and `M6` tool changes.
    pub stonesender: bool,
}

/// Max characters inside a comment (GRBL's line buffer is small).
const COMMENT_MAX: usize = 70;

struct Emitter {
    out: String,
    dec: usize,
    line_no: Option<u32>,
    motion: Option<&'static str>,
    feed: Option<String>,
    x: Option<String>,
    y: Option<String>,
    z: Option<String>,
    pos: Option<P3>,
    /// The move being written, and the move of every line so far.
    at: Option<(u32, u32)>,
    map: LineMoves,
}

impl Emitter {
    fn line(&mut self, s: &str) {
        if let Some(n) = self.line_no.as_mut() {
            self.out.push_str(&format!("N{n} "));
            *n += 10;
        }
        self.out.push_str(s);
        self.out.push('\n');
        self.map.push(self.at);
    }

    /// One StoneSender header record: `;stonesender {"v":1,…}`. Semicolon
    /// comments are stripped by StoneSender and ignored by GRBL.
    fn meta(&mut self, mut rec: Value) {
        if let Value::Object(m) = &mut rec {
            m.insert("v".into(), json!(1));
        }
        self.out.push_str(";stonesender ");
        self.out.push_str(&rec.to_string());
        self.out.push('\n');
        self.map.push(None);
    }

    fn comment(&mut self, s: &str) {
        self.out.push('(');
        self.out.push_str(&sanitize_comment(s, COMMENT_MAX));
        self.out.push_str(")\n");
        self.map.push(None);
    }

    fn num(&self, v: f64) -> String {
        fmt_fixed(v, self.dec)
    }

    /// Motion block with modal suppression. `force_xy` always writes X/Y.
    fn block(
        &mut self,
        g: &'static str,
        [x, y, z]: [Option<f64>; 3],
        extra: &str,
        force_xy: bool,
        feed: Option<f64>,
    ) {
        let mut words = String::new();
        let mut axis =
            |name: char, v: Option<f64>, last: &mut Option<String>, force: bool, dec: usize| {
                if let Some(v) = v {
                    let s = fmt_fixed(v, dec);
                    if force || last.as_deref() != Some(s.as_str()) {
                        words.push_str(&format!(" {name}{s}"));
                        *last = Some(s);
                    }
                }
            };
        let dec = self.dec;
        axis('X', x, &mut self.x, force_xy, dec);
        axis('Y', y, &mut self.y, force_xy, dec);
        axis('Z', z, &mut self.z, false, dec);
        if words.is_empty() && extra.is_empty() {
            return;
        }
        words.push_str(extra);
        if let Some(f) = feed {
            let s = fmt_trim(f, 1);
            if self.feed.as_deref() != Some(s.as_str()) {
                words.push_str(&format!(" F{s}"));
                self.feed = Some(s);
            }
        }
        let head = if self.motion == Some(g) { "" } else { g };
        self.motion = Some(g);
        let text = format!("{head}{words}");
        self.line(text.trim_start());
    }

    fn rapid(&mut self, to: P3) {
        let xy_same = self.x.as_deref() == Some(self.num(to.x).as_str())
            && self.y.as_deref() == Some(self.num(to.y).as_str());
        let up = self.pos.is_none_or(|p| to.z > p.z);
        if xy_same {
            self.block("G0", [None, None, Some(to.z)], "", false, None);
        } else if up {
            self.block("G0", [None, None, Some(to.z)], "", false, None);
            self.block("G0", [Some(to.x), Some(to.y), None], "", false, None);
        } else {
            self.block("G0", [Some(to.x), Some(to.y), None], "", false, None);
            self.block("G0", [None, None, Some(to.z)], "", false, None);
        }
        self.pos = Some(to);
    }

    fn linear(&mut self, to: P3, feed: f64) {
        self.block(
            "G1",
            [Some(to.x), Some(to.y), Some(to.z)],
            "",
            false,
            Some(feed),
        );
        self.pos = Some(to);
    }

    fn arc(
        &mut self,
        to: P3,
        center: crate::geom::P2,
        cw: bool,
        feed: f64,
    ) -> Result<(), PostError> {
        let from = self
            .pos
            .ok_or_else(|| PostError::Invalid("arc with unknown start".into()))?;
        let ij = format!(
            " I{} J{}",
            self.num(center.x - from.x),
            self.num(center.y - from.y)
        );
        self.block(
            if cw { "G2" } else { "G3" },
            [Some(to.x), Some(to.y), Some(to.z)],
            &ij,
            true,
            Some(feed),
        );
        self.pos = Some(to);
        Ok(())
    }
}

fn tool_desc(t: &Tool, dec: usize) -> String {
    let kind = match &t.kind {
        ToolKind::FlatEndmill => "flat endmill".to_string(),
        ToolKind::BallEndmill => "ball endmill".to_string(),
        ToolKind::Chamfer { angle } => format!("chamfer {}deg", fmt_trim(*angle, 1)),
        ToolKind::Drill { point_angle } => format!("drill {}deg", fmt_trim(*point_angle, 1)),
        ToolKind::VBit { angle, .. } => format!("V-bit {}deg", fmt_trim(*angle, 1)),
    };
    format!(
        "T{} D{} {kind} - {}",
        t.number,
        fmt_fixed(t.diameter, dec),
        t.name
    )
}

/// Header numbers: mm, 4 decimals.
fn r4(v: f64) -> f64 {
    (v * 1e4).round() / 1e4
}

/// StoneSender tool record (its tool kinds: flat, ball, vbit, engraver, drill).
fn tool_record(t: &Tool) -> Value {
    let (kind, angle, tip) = match t.kind {
        ToolKind::FlatEndmill => ("flat", None, None),
        ToolKind::BallEndmill => ("ball", None, None),
        ToolKind::VBit { angle, tip_dia } if tip_dia > 0.01 => {
            ("engraver", Some(angle), Some(tip_dia))
        }
        ToolKind::VBit { angle, .. } => ("vbit", Some(angle), None),
        ToolKind::Chamfer { angle } => ("vbit", Some(angle), None),
        ToolKind::Drill { point_angle } => ("drill", Some(point_angle), None),
    };
    let mut r = json!({
        "kind": "tool",
        "number": t.number,
        "type": kind,
        "diameter": r4(t.diameter),
        "fluteLength": r4(t.flute_length),
        "stickout": r4(t.stickout),
    });
    if let Some(a) = angle {
        r["angle"] = json!(r4(a.clamp(5.0, 179.0)));
    }
    if let Some(d) = tip {
        r["tipDiameter"] = json!(r4(d));
    }
    let name: String = clean_text(&t.name).trim().chars().take(200).collect();
    if !name.is_empty() {
        r["description"] = json!(name);
    }
    r
}

fn wcs_desc(w: WcsOrigin) -> &'static str {
    match w {
        WcsOrigin::StockTopFrontLeft => "stock top, front-left corner",
        WcsOrigin::StockTopCenter => "stock top, center",
        WcsOrigin::StockBottomFrontLeft => "stock bottom, front-left corner",
        WcsOrigin::ModelOrigin => "model origin",
        WcsOrigin::ModelTopFrontLeft => "model top, front-left corner",
        WcsOrigin::ModelTopCenter => "model top, center",
        WcsOrigin::Point => "picked point",
    }
}

impl Post for Grbl {
    fn emit_mapped(
        &self,
        setup: &Setup,
        paths: &[Toolpath],
        tools: &[Tool],
    ) -> Result<(String, LineMoves), PostError> {
        let cfg = &setup.post;
        let dec = cfg.decimals as usize;
        let mut e = Emitter {
            out: String::new(),
            dec,
            line_no: cfg.line_numbers.then_some(10),
            motion: None,
            feed: None,
            x: None,
            y: None,
            z: None,
            pos: None,
            at: None,
            map: Vec::new(),
        };
        let tool_of = |id: u32| {
            tools
                .iter()
                .find(|t| t.id == id)
                .ok_or(PostError::UnknownTool(id))
        };

        // Header.
        let mut seen = Vec::new();
        for tp in paths {
            if !seen.contains(&tp.tool_id) {
                seen.push(tp.tool_id);
            }
        }
        if self.stonesender {
            let name: String = clean_text(&setup.name).trim().chars().take(200).collect();
            e.meta(json!({
                "kind": "job",
                "generator": format!("StonePath {}", env!("CARGO_PKG_VERSION")),
                "machine": "milling",
                "units": "mm",
                "program": name,
                "wcs": 1,
            }));
            // Stock in work coordinates.
            let (o, st) = (wcs_origin(setup), &setup.stock);
            let min = [
                st.min_corner.x - o.x,
                st.min_corner.y - o.y,
                st.min_corner.z - o.z,
            ];
            e.meta(json!({
                "kind": "stock",
                "min": [r4(min[0]), r4(min[1]), r4(min[2])],
                "max": [r4(min[0] + st.size.x), r4(min[1] + st.size.y), r4(min[2] + st.size.z)],
            }));
            for &id in &seen {
                e.meta(tool_record(tool_of(id)?));
            }
        }
        let flavor = if self.stonesender {
            "GRBL for StoneSender"
        } else {
            "GRBL"
        };
        e.comment(&format!(
            "StonePath {} - {flavor}",
            env!("CARGO_PKG_VERSION")
        ));
        e.comment(&format!("Setup: {}", setup.name));
        e.comment(&format!("WCS G54: {}", wcs_desc(setup.wcs_origin)));
        let s = setup.stock.size;
        e.comment(&format!(
            "Stock: {} x {} x {} mm",
            fmt_trim(s.x, dec),
            fmt_trim(s.y, dec),
            fmt_trim(s.z, dec)
        ));
        e.comment("Tools:");
        for &id in &seen {
            e.comment(&format!("  {}", tool_desc(tool_of(id)?, dec)));
        }
        e.comment("Operations:");
        for (i, tp) in paths.iter().enumerate() {
            e.comment(&format!(
                "  {}. {} - T{}",
                i + 1,
                tp.op_name,
                tool_of(tp.tool_id)?.number
            ));
        }
        e.line("G90 G94 G17");
        e.line("G21");
        e.line("G54");

        let mut current_tool: Option<u32> = None;
        let mut spindle: Option<String> = None;
        for (i, tp) in paths.iter().enumerate() {
            let tool = tool_of(tp.tool_id)?;
            if self.stonesender {
                let name: String = clean_text(&tp.op_name).trim().chars().take(200).collect();
                e.meta(json!({"kind": "op", "index": i, "name": name, "tool": tool.number}));
            }
            if current_tool != Some(tool.id) {
                match (current_tool.is_some(), self.stonesender) {
                    (true, false) => {
                        e.line("M5");
                        spindle = None;
                        e.comment(&format!("Tool change: {}", tool_desc(tool, dec)));
                        e.comment("Change tool, re-zero Z, then resume");
                        e.line("M0");
                    }
                    (true, true) => {
                        e.line("M5");
                        spindle = None;
                        e.comment(&format!("Tool change: {}", tool_desc(tool, dec)));
                        e.line(&format!("T{} M6", tool.number));
                    }
                    (false, false) => e.comment(&format!("Tool: {}", tool_desc(tool, dec))),
                    (false, true) => {
                        e.comment(&format!("Fit {} before starting", tool_desc(tool, dec)));
                        e.line(&format!("T{}", tool.number));
                    }
                }
                current_tool = Some(tool.id);
            }
            e.comment(&format!("Op: {}", tp.op_name));
            let s = fmt_trim(tp.rpm, 0);
            if spindle.as_deref() != Some(s.as_str()) {
                e.line(&format!("S{s} M3"));
                if cfg.spin_up_secs > 0.0 {
                    e.line(&format!("G4 P{}", fmt_trim(cfg.spin_up_secs, 3)));
                }
                spindle = Some(s);
            }
            for (j, m) in tp.moves.iter().enumerate() {
                e.at = Some((i as u32, j as u32));
                match (m.kind.is_rapid(), m.seg) {
                    (true, seg) => e.rapid(seg.end()),
                    (false, Seg::Line { to }) => e.linear(to, feed_of(m.feed)?),
                    (false, Seg::Arc { to, center, cw }) => {
                        e.arc(to, center, cw, feed_of(m.feed)?)?
                    }
                    // G4 is non-modal: motion mode and position are unchanged.
                    (false, Seg::Dwell { secs, .. }) => {
                        e.line(&format!("G4 P{}", fmt_trim(secs, 3)))
                    }
                }
            }
            e.at = None;
        }
        e.line("M5");
        e.line("M30");
        Ok((e.out, e.map))
    }
}

fn feed_of(f: Option<f64>) -> Result<f64, PostError> {
    f.filter(|f| *f > 0.0)
        .ok_or_else(|| PostError::Invalid("cutting move without a feed rate".into()))
}
