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

/// Paths passed to a post are already in the setup's WCS.
pub trait Post {
    fn emit(&self, setup: &Setup, paths: &[Toolpath], tools: &[Tool]) -> Result<String, PostError>;
}

pub fn post_for(kind: PostKind) -> Box<dyn Post> {
    match kind {
        PostKind::Grbl => Box::new(Grbl),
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

/// Make text safe inside a `( … )` comment and keep lines short enough for
/// small controller line buffers.
pub fn sanitize_comment(s: &str, max_len: usize) -> String {
    let mut out: String = s
        .chars()
        .map(|c| match c {
            '(' => '[',
            ')' => ']',
            c if c.is_ascii() && !c.is_ascii_control() => c,
            _ => '?',
        })
        .collect();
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
        assert_eq!(sanitize_comment("6 mm (flat) Ø", 70), "6 mm [flat] ?");
        assert_eq!(sanitize_comment("abcdef", 3), "abc");
    }
}
