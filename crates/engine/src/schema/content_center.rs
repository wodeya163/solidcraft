//! Contracts and result types for the Content Center commands in `cmd/content_center.rs`:
//! `content_center.list`, `content_center.publish`, `content_center.insert` and
//! `content_center.remove`.
//!
//! A Content Center entry is a saved design kept as a snapshot in the user's data folder
//! (`<data>/content-center/parts`), with the name, category, description, tags and the user
//! parameters it was published with. Insert places the snapshot as a linked component, as
//! `component.insert_design` does, so it stays parametric and Update Links can refresh it.

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// List the published parts, optionally of one category.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentCenterListParams {
    /// The category to list. Omitted or null: every category.
    #[serde(default)]
    pub category: Option<String>,
}

/// Publish a saved design as a Content Center part: a copy of its file in the data folder, and
/// an entry naming it.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentCenterPublishParams {
    /// The saved design (`sc` or `json`) to publish. Omitted: the design that is open, which
    /// must be saved first.
    #[serde(default)]
    pub path: Option<String>,
    /// The name shown in the Content Center, 1 to 128 bytes. Omitted: the design's own name.
    #[serde(default)]
    pub name: Option<String>,
    /// The category it is filed under, 0 to 64 bytes. Omitted or empty: uncategorized.
    #[serde(default)]
    pub category: Option<String>,
    /// A short description, 0 to 512 bytes, without control characters.
    #[serde(default)]
    pub description: Option<String>,
    /// Up to 10 tags, each 1 to 32 bytes; they narrow the search.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Replace an entry of the same name in the same category, keeping its id. Without it such
    /// a name is refused and nothing changes.
    #[serde(default)]
    pub replace: bool,
}

/// Insert a part: a published one, or one of the built-in standard parts.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentCenterInsertParams {
    /// The entry's id, as `content_center.list` gives it: `part-…` for a published part,
    /// `builtin:<family>` for a standard part of the built-in library.
    pub id: String,
    /// The size of a built-in part (`M6`, `608`, `1/2-13 UNC`): required for one.
    #[serde(default)]
    pub size: Option<String>,
    /// The length in mm of a built-in screw, bolt, set screw or pin. Omitted: the standard
    /// length near 2.5 d.
    #[serde(default)]
    pub length: Option<f64>,
    /// Where a built-in part seats, in mm: one point per hole (its rim or wall), as
    /// `parts.insert` takes them.
    #[serde(default)]
    pub at: Option<Vec<[f64; 3]>>,
    /// Where a built-in part goes when no hole is picked: the point its seating plane reaches.
    #[serde(default)]
    pub point: Option<[f64; 3]>,
    /// The built-in part's +z at `point`, from the shank's tip toward the head.
    #[serde(default)]
    pub direction: Option<[f64; 3]>,
    /// Turn a built-in part over where it sits.
    #[serde(default)]
    pub flip: bool,
    /// The built-in part's physical material. Omitted: Steel.
    #[serde(default)]
    pub material: Option<String>,
    /// The component's name, 1 to 128 bytes. Omitted: the part's name.
    #[serde(default)]
    pub name: Option<String>,
    /// The parent component, by id or name. Omitted: the active one.
    #[serde(default)]
    pub parent: Option<String>,
    /// Where a published part goes, in mm, from the parent's origin. Omitted: the origin.
    #[serde(default)]
    pub translate: Option<[f64; 3]>,
    /// Insert a published part as a free occurrence, reusing an existing link to the same file
    /// when available.
    #[serde(default)]
    pub reuse: bool,
}

/// Remove a published part: its entry and its snapshot copy.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentCenterRemoveParams {
    /// The entry's id.
    pub id: String,
}

/// A user parameter as published with the part.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ContentCenterParameter {
    /// The parameter's name.
    pub name: String,
    /// The expression it was saved with.
    pub expression: String,
    /// Its unit (`mm`, `deg`…), empty when it has none.
    #[serde(default)]
    pub unit: String,
}

/// A published part as it is stored and listed.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ContentCenterEntry {
    /// The entry's id: `part-` and the first 12 hex digits of the published file's content hash.
    pub id: String,
    /// The name it is shown and inserted with.
    pub name: String,
    /// The category it is filed under, empty when uncategorized.
    #[serde(default)]
    pub category: String,
    /// A short description.
    #[serde(default)]
    pub description: String,
    /// Tags that narrow the search.
    #[serde(default)]
    pub tags: Vec<String>,
    /// The user parameters the design was published with.
    #[serde(default)]
    pub parameters: Vec<ContentCenterParameter>,
    /// The snapshot's path, relative to the Content Center folder: `parts/part-….sc`.
    pub file: String,
    /// The snapshot's size in bytes.
    #[serde(default)]
    pub bytes: u64,
    /// The design file it was published from, for reference only.
    #[serde(default)]
    pub source: String,
}

/// A listed part: the entry and where its snapshot is now, or a built-in standard part.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ContentCenterListed {
    /// The entry's id.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its category, empty when uncategorized.
    pub category: String,
    /// Its description.
    pub description: String,
    /// Its tags.
    pub tags: Vec<String>,
    /// Its user parameters (built-in parts have none: their table gives the dimensions).
    pub parameters: Vec<ContentCenterParameter>,
    /// The snapshot's absolute path (empty for a built-in part).
    pub path: String,
    /// The snapshot's size in bytes (0 for a built-in part).
    pub bytes: u64,
    /// The design file it was published from (empty for a built-in part).
    pub source: String,
    /// Whether the snapshot is still on disk (always true for a built-in part).
    pub present: bool,
    /// Whether this is a built-in standard part rather than a published design.
    pub builtin: bool,
    /// A built-in part's family (`parts.insert`'s `family`); empty for a published part.
    pub family: String,
    /// The catalog a built-in part is filed under: `ISO`, `GOST` or `ASME`.
    pub catalog: String,
    /// A built-in part's standard (`ISO 4762`); empty for a published part.
    pub standard: String,
    /// A built-in part's unit system: `metric` or `inch`.
    pub system: String,
}

/// A category and how many parts it holds.
#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct ContentCenterCategory {
    /// The category's name, empty for uncategorized parts.
    pub name: String,
    /// How many parts it holds.
    pub entries: usize,
}

/// What `content_center.list` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ContentCenterListedParts {
    /// The folder that holds the index and the snapshots.
    pub root: String,
    /// Every category, with its count, sorted by name (uncategorized last).
    pub categories: Vec<ContentCenterCategory>,
    /// The entries, sorted by category then name.
    pub entries: Vec<ContentCenterListed>,
}

/// What `content_center.publish` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ContentCenterPublished {
    /// The entry written.
    pub entry: ContentCenterListed,
    /// How many entries the Content Center holds now.
    pub entries: usize,
}

/// What `content_center.insert` returns: the entry it placed, and the link that was made.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ContentCenterInserted {
    /// The entry's id.
    pub entry: String,
    /// What `component.insert_design` returned: the new component, its bodies and warnings.
    #[schemars(schema_with = "insert_result_schema")]
    pub result: Value,
}

/// What `content_center.remove` returns.
#[derive(Debug, Serialize, JsonSchema)]
pub struct ContentCenterRemoved {
    /// The entry's id.
    pub id: String,
    /// Always true: the entry and its snapshot are gone.
    pub removed: bool,
    /// How many entries the Content Center holds now.
    pub entries: usize,
}

fn insert_result_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "description": "What component.insert_design returned: `component`, `name`, the bodies and canvases that came in, and warnings.",
        "type": "object"
    })
}
