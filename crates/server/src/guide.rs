//! What agents read before they draw: the workflow and the Artist Guide.
use serde_json::{Value, json};

pub const WORKFLOW: &str = include_str!("../../../skills/pixel-artist/SKILL.md");
pub const WORKFLOW_URI: &str = "pixelator://workflow";
pub const ARTIST_GUIDE_TEXT: &str =
    include_str!("../../../skills/pixel-artist/references/artist-guide.md");
pub const ARTIST_GUIDE_VERSION: &str = "2026-12-27.1";
pub const ARTIST_GUIDE_URI: &str = "pixelator://artist-guide";

/// Names the guide without its text, for answers to agents that have just read it.
pub fn artist_guide_reference() -> Value {
    json!({ "version": ARTIST_GUIDE_VERSION, "uri": ARTIST_GUIDE_URI })
}

/// The guide with its text.
pub fn artist_guide() -> Value {
    json!({ "version": ARTIST_GUIDE_VERSION, "uri": ARTIST_GUIDE_URI, "text": ARTIST_GUIDE_TEXT })
}
