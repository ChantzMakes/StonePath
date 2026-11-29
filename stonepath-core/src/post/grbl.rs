//! GRBL 1.1 post.
//!
//! - G21 / G90 / G94 / G17, G54. Arcs as G2/G3 with incremental I/J.
//! - GRBL has no tool changer: tool changes are `M5`, a comment and `M0`.
//! - Rapids are never diagonal in Z: Z first when going up, XY first when
//!   going down (the validator assumes exactly this).

use super::{Post, PostError, fmt_fixed, fmt_trim, sanitize_comment};
use crate::geom::P3;
use crate::model::{Setup, Tool, ToolKind, WcsOrigin};
use crate::toolpath::{Seg, Toolpath};

pub struct Grbl;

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
}

impl Emitter {
    fn line(&mut self, s: &str) {
        if let Some(n) = self.line_no.as_mut() {
            self.out.push_str(&format!("N{n} "));
            *n += 10;
        }
        self.out.push_str(s);
        self.out.push('\n');
    }

    fn comment(&mut self, s: &str) {
        self.out.push('(');
        self.out.push_str(&sanitize_comment(s, COMMENT_MAX));
        self.out.push_str(")\n");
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

fn wcs_desc(w: WcsOrigin) -> &'static str {
    match w {
        WcsOrigin::StockTopFrontLeft => "stock top, front-left corner",
        WcsOrigin::StockTopCenter => "stock top, center",
        WcsOrigin::StockBottomFrontLeft => "stock bottom, front-left corner",
        WcsOrigin::ModelOrigin => "model origin",
    }
}

impl Post for Grbl {
    fn emit(&self, setup: &Setup, paths: &[Toolpath], tools: &[Tool]) -> Result<String, PostError> {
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
        };
        let tool_of = |id: u32| {
            tools
                .iter()
                .find(|t| t.id == id)
                .ok_or(PostError::UnknownTool(id))
        };

        // Header.
        e.comment(&format!("StonePath {} - GRBL", env!("CARGO_PKG_VERSION")));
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
        let mut seen = Vec::new();
        for tp in paths {
            if !seen.contains(&tp.tool_id) {
                seen.push(tp.tool_id);
                e.comment(&format!("  {}", tool_desc(tool_of(tp.tool_id)?, dec)));
            }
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
        for tp in paths {
            let tool = tool_of(tp.tool_id)?;
            if current_tool != Some(tool.id) {
                if current_tool.is_some() {
                    e.line("M5");
                    spindle = None;
                    e.comment(&format!("Tool change: {}", tool_desc(tool, dec)));
                    e.comment("Change tool, re-zero Z, then resume");
                    e.line("M0");
                } else {
                    e.comment(&format!("Tool: {}", tool_desc(tool, dec)));
                }
                current_tool = Some(tool.id);
            }
            e.comment(&format!("Op: {}", tp.op_name));
            let s = fmt_trim(tp.rpm, 0);
            if spindle.as_deref() != Some(s.as_str()) {
                e.line(&format!("S{s} M3"));
                spindle = Some(s);
            }
            for m in &tp.moves {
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
        }
        e.line("M5");
        e.line("M30");
        Ok(e.out)
    }
}

fn feed_of(f: Option<f64>) -> Result<f64, PostError> {
    f.filter(|f| *f > 0.0)
        .ok_or_else(|| PostError::Invalid("cutting move without a feed rate".into()))
}
