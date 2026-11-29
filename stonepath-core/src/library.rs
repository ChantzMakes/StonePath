//! Tool library: the user's tools with feeds/speeds per material, kept in a
//! JSON file outside projects. Tools are copied into a project with the feeds
//! of one preset; the project never refers back to the library.
//!
//! Nothing here has defaults: every tool and preset is entered by the user
//! (plan §11).

use crate::model::{Feeds, Tool, ToolKind};
use serde::{Deserialize, Serialize};

/// File-format version written into every library.
pub const LIBRARY_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ToolLibrary {
    pub format_version: u32,
    #[serde(default)]
    pub tools: Vec<LibraryTool>,
}

impl Default for ToolLibrary {
    fn default() -> Self {
        Self {
            format_version: LIBRARY_FORMAT_VERSION,
            tools: Vec::new(),
        }
    }
}

/// A tool's geometry plus its feeds for each material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryTool {
    /// Unique within the library.
    pub id: u32,
    pub number: u32,
    pub name: String,
    pub kind: ToolKind,
    pub diameter: f64,
    pub flute_length: f64,
    pub stickout: f64,
    #[serde(default)]
    pub presets: Vec<FeedPreset>,
}

/// Feeds and speeds for one material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FeedPreset {
    pub material: String,
    pub feeds: Feeds,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum LibraryError {
    #[error("invalid tool library JSON: {0}")]
    Json(String),
    #[error("unsupported tool library format version {found} (this build reads up to {supported})")]
    Version { found: u32, supported: u32 },
}

pub fn library_from_json(s: &str) -> Result<ToolLibrary, LibraryError> {
    let l: ToolLibrary = serde_json::from_str(s).map_err(|e| LibraryError::Json(e.to_string()))?;
    if l.format_version > LIBRARY_FORMAT_VERSION {
        return Err(LibraryError::Version {
            found: l.format_version,
            supported: LIBRARY_FORMAT_VERSION,
        });
    }
    Ok(l)
}

pub fn library_to_json(l: &ToolLibrary) -> String {
    serde_json::to_string_pretty(l).expect("ToolLibrary serialization is infallible")
}

fn feeds_ok(f: &Feeds) -> bool {
    [f.rpm, f.cut, f.plunge, f.ramp]
        .iter()
        .all(|v| v.is_finite() && *v > 0.0)
}

impl ToolLibrary {
    /// Problems that should be fixed before saving, as messages.
    pub fn problems(&self) -> Vec<String> {
        let mut v = Vec::new();
        for (i, t) in self.tools.iter().enumerate() {
            let who = format!("T{} {}", t.number, t.name);
            if self.tools[..i].iter().any(|o| o.id == t.id) {
                v.push(format!("{who}: duplicate library id {}", t.id));
            }
            if !(t.diameter > 0.0 && t.flute_length > 0.0 && t.stickout > 0.0) {
                v.push(format!(
                    "{who}: diameter, flute length and stickout must be greater than 0"
                ));
            }
            for (k, p) in t.presets.iter().enumerate() {
                if p.material.trim().is_empty() {
                    v.push(format!("{who}: a preset has no material name"));
                } else if t.presets[..k]
                    .iter()
                    .any(|o| o.material.trim().eq_ignore_ascii_case(p.material.trim()))
                {
                    v.push(format!("{who}: two presets for {}", p.material.trim()));
                }
                if !feeds_ok(&p.feeds) {
                    v.push(format!(
                        "{who} / {}: RPM and feeds must be greater than 0",
                        p.material.trim()
                    ));
                }
            }
        }
        v
    }

    /// Every material named by a preset, sorted, without duplicates
    /// (case-insensitive).
    pub fn materials(&self) -> Vec<String> {
        let mut m: Vec<String> = Vec::new();
        for p in self.tools.iter().flat_map(|t| &t.presets) {
            let name = p.material.trim();
            if !name.is_empty() && !m.iter().any(|x| x.eq_ignore_ascii_case(name)) {
                m.push(name.to_string());
            }
        }
        m.sort_by_key(|s| s.to_lowercase());
        m
    }

    /// Smallest id not used yet.
    pub fn next_id(&self) -> u32 {
        self.tools.iter().map(|t| t.id).max().map_or(1, |m| m + 1)
    }
}

impl LibraryTool {
    /// Copy into a project as tool `id`, with the feeds of `preset`.
    pub fn to_project_tool(&self, preset: &FeedPreset, id: u32) -> Tool {
        Tool {
            id,
            number: self.number,
            name: self.name.clone(),
            kind: self.kind.clone(),
            diameter: self.diameter,
            flute_length: self.flute_length,
            stickout: self.stickout,
            feeds: preset.feeds.clone(),
        }
    }

    /// A library entry for a project tool, with its feeds as the preset for
    /// `material`.
    pub fn from_tool(t: &Tool, id: u32, material: &str) -> Self {
        Self {
            id,
            number: t.number,
            name: t.name.clone(),
            kind: t.kind.clone(),
            diameter: t.diameter,
            flute_length: t.flute_length,
            stickout: t.stickout,
            presets: vec![FeedPreset {
                material: material.trim().to_string(),
                feeds: t.feeds.clone(),
                notes: String::new(),
            }],
        }
    }

    pub fn preset(&self, material: &str) -> Option<&FeedPreset> {
        let m = material.trim();
        self.presets
            .iter()
            .find(|p| p.material.trim().eq_ignore_ascii_case(m))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::tool6;

    fn feeds(rpm: f64) -> Feeds {
        Feeds {
            rpm,
            cut: 300.0,
            plunge: 100.0,
            ramp: 150.0,
        }
    }

    fn lib() -> ToolLibrary {
        let mut t = LibraryTool::from_tool(&tool6(), 1, " MDF ");
        t.presets.push(FeedPreset {
            material: "6061 aluminium".into(),
            feeds: feeds(18000.0),
            notes: "single flute".into(),
        });
        ToolLibrary {
            tools: vec![t],
            ..ToolLibrary::default()
        }
    }

    #[test]
    fn round_trips_and_checks_version() {
        let l = lib();
        assert_eq!(library_from_json(&library_to_json(&l)).unwrap(), l);
        assert!(matches!(
            library_from_json(r#"{"format_version": 99}"#),
            Err(LibraryError::Version { found: 99, .. })
        ));
        assert_eq!(
            library_from_json(r#"{"format_version": 1}"#).unwrap(),
            ToolLibrary::default()
        );
        assert!(library_from_json("[").is_err());
    }

    #[test]
    fn copies_into_projects_with_the_chosen_preset() {
        let l = lib();
        let t = &l.tools[0];
        assert_eq!(t.presets[0].material, "MDF", "trimmed");
        let p = t.preset("mdf").unwrap();
        let tool = t.to_project_tool(p, 7);
        assert_eq!(tool, Tool { id: 7, ..tool6() });
        let al = t.to_project_tool(t.preset("6061 Aluminium").unwrap(), 8);
        assert_eq!(al.feeds.rpm, 18000.0);
        assert!(t.preset("oak").is_none());
        assert_eq!(l.materials(), vec!["6061 aluminium", "MDF"]);
        assert_eq!(l.next_id(), 2);
    }

    #[test]
    fn problems_are_reported() {
        assert!(lib().problems().is_empty());
        let mut l = lib();
        l.tools.push(l.tools[0].clone());
        l.tools[0].presets.push(FeedPreset {
            material: "mdf".into(),
            feeds: feeds(0.0),
            notes: String::new(),
        });
        l.tools[0].presets.push(FeedPreset {
            material: " ".into(),
            feeds: feeds(1.0),
            notes: String::new(),
        });
        l.tools[1].diameter = 0.0;
        let p = l.problems();
        assert!(
            p.iter().any(|m| m.contains("duplicate library id")),
            "{p:?}"
        );
        assert!(p.iter().any(|m| m.contains("two presets for mdf")), "{p:?}");
        assert!(
            p.iter()
                .any(|m| m.contains("must be greater than 0") && m.contains("mdf"))
        );
        assert!(p.iter().any(|m| m.contains("no material name")));
        assert!(p.iter().any(|m| m.contains("diameter")));
    }
}
