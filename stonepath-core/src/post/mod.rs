//! Post-processors: the only code that knows G-code syntax.

mod grbl;

pub use grbl::Grbl;

use crate::model::{PostKind, Setup, Tool};
use crate::toolpath::Toolpath;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PostError {
    #[error("tool id {0} not found")]
    UnknownTool(u32),
    #[error("{0}")]
    Invalid(String),
}

/// For each output line, the move it came from: (index into the paths,
/// index into that path's moves). None for headers, comments and tool
/// changes.
pub type LineMoves = Vec<Option<(u32, u32)>>;

/// Paths passed to a post are already in the setup's WCS.
pub trait Post {
    /// The program, and which move each of its lines belongs to (so the app
    /// can highlight the move for a selected line).
    fn emit_mapped(
        &self,
        setup: &Setup,
        paths: &[Toolpath],
        tools: &[Tool],
    ) -> Result<(String, LineMoves), PostError>;

    fn emit(&self, setup: &Setup, paths: &[Toolpath], tools: &[Tool]) -> Result<String, PostError> {
        self.emit_mapped(setup, paths, tools).map(|(g, _)| g)
    }
}

pub fn post_for(kind: PostKind) -> Box<dyn Post> {
    match kind {
        PostKind::Grbl => Box::new(Grbl { stonesender: false }),
        PostKind::StoneSender => Box::new(Grbl { stonesender: true }),
    }
}

/// Fixed-decimal number with "-0.000" normalized to "0.000".
pub fn fmt_fixed(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if s.starts_with('-') && s[1..].chars().all(|c| c == '0' || c == '.') {
        s[1..].to_string()
    } else {
        s
    }
}

/// Like [`fmt_fixed`] but without trailing zeros (for F, S, P words).
pub fn fmt_trim(v: f64, decimals: usize) -> String {
    let s = fmt_fixed(v, decimals);
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Text safe inside a `( … )` comment and a JSON string: printable ASCII
/// without `( ) ? ! ~ " \`. GRBL acts on `?`, `!` and `~` (status, feed
/// hold, resume) wherever they appear, comments included, if a sender passes
/// comments on. Common symbols get ASCII spellings.
pub fn clean_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '°' => out.push_str("deg"),
            'Ø' | 'ø' | '⌀' => out.push('D'),
            '"' | '″' => out.push_str("in"),
            '(' => out.push('['),
            ')' => out.push(']'),
            '–' | '—' => out.push('-'),
            '‘' | '’' | '“' | '”' => out.push('\''),
            '\t' => out.push(' '),
            '?' | '!' | '~' | '\\' => out.push('_'),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push('_'),
        }
    }
    out
}

/// [`clean_text`], cut to `max_len` characters so lines stay short enough
/// for small controller line buffers.
pub fn sanitize_comment(s: &str, max_len: usize) -> String {
    let mut out = clean_text(s);
    if out.len() > max_len {
        out.truncate(max_len);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formatting() {
        assert_eq!(fmt_fixed(1.23456, 3), "1.235");
        assert_eq!(fmt_fixed(-0.0001, 3), "0.000");
        assert_eq!(fmt_fixed(-2.0, 3), "-2.000");
        assert_eq!(fmt_trim(800.0, 3), "800");
        assert_eq!(fmt_trim(333.3333, 1), "333.3");
    }

    #[test]
    fn comments_are_sanitized() {
        assert_eq!(sanitize_comment("6 mm (flat) Ø", 70), "6 mm [flat] D");
        assert_eq!(sanitize_comment("abcdef", 3), "abc");
        // Real-time characters never reach the controller, even in comments.
        assert_eq!(
            clean_text("Go! now? ~ok \"x\" 90° a\\b  c"),
            "Go_ now_ _ok inxin 90deg a_b  c"
        );
    }
}
