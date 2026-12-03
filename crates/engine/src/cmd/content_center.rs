//! The Content Center: published parts in the user's data folder.
//!
//! A part is a saved design, kept as a snapshot copy under `<data>/content-center/parts` and
//! named by an entry in `<data>/content-center/index.json`. Publishing is a deliberate copy:
//! the design it came from is never changed, and editing that design later does not change the
//! snapshot. Inserting a part is `component.insert_design` on the snapshot, so the part comes in
//! as a linked component that keeps its history and parameters and can be refreshed with
//! Update Links.
//!
//! The index is one small JSON file with bounded names, descriptions and tags; a damaged or
//! foreign index is reported, never guessed at.

use super::CommandSpec;
use crate::params::bad;
use crate::schema::content_center::{
    ContentCenterCategory, ContentCenterEntry, ContentCenterInsertParams, ContentCenterInserted, ContentCenterListParams, ContentCenterListed,
    ContentCenterListedParts, ContentCenterParameter, ContentCenterPublishParams, ContentCenterPublished, ContentCenterRemoveParams,
    ContentCenterRemoved,
};
use crate::schema::{TypedContract, output_schema_for};
use crate::{Result, Session};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

const LIST_CONTRACT: TypedContract<ContentCenterListParams> = TypedContract::new();
const PUBLISH_CONTRACT: TypedContract<ContentCenterPublishParams> = TypedContract::new();
const INSERT_CONTRACT: TypedContract<ContentCenterInsertParams> = TypedContract::new();
const REMOVE_CONTRACT: TypedContract<ContentCenterRemoveParams> = TypedContract::new();

/// The index's format, written and required on read.
const FORMAT: &str = "solidcraft-content-center/1";
/// At most this many entries: the same bound a material library keeps.
const MAX_ENTRIES: usize = 1024;

pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("content_center.list", "Content Center", crate::checked!("content_center.list", list))
        .icon("library")
        .noundo()
        .doc_only()
        .read_only()
        .contract(&LIST_CONTRACT)
        .output(output_schema_for::<ContentCenterListedParts>)
        .params(
            "category? → root (the folder that holds the index and the snapshots), categories (name and count, uncategorized last) and \
             entries (id, name, category, description, tags, parameters, path, bytes, source, present), sorted by category then name",
        ),
    CommandSpec::new("content_center.publish", "Publish to Content Center", crate::checked!("content_center.publish", publish))
        .icon("export")
        .noundo()
        .doc_only()
        .contract(&PUBLISH_CONTRACT)
        .output(output_schema_for::<ContentCenterPublished>)
        .params(
            "path? (default: the design that is open, which must be saved); name? (default: the design's name); category?, description?, tags? \
             (narrow the search), replace? false (without it an entry of the same name in the same category is refused) → the entry written and \
             the entry count; copies the design file into the Content Center, never changes the design",
        ),
    CommandSpec::new("content_center.insert", "Insert from Content Center", crate::checked!("content_center.insert", insert)).begins_edit()
        .icon("component")
        .contract(&INSERT_CONTRACT)
        .output(output_schema_for::<ContentCenterInserted>)
        .params(
            "id: an entry as content_center.list gives it; name? (default: the part's name); parent? (default: the active component); \
             translate?: [x,y,z] in mm from the parent's origin (default [0,0,0]); reuse? false → the component.insert_design result for the \
             snapshot, as a linked component with its history and parameters",
        ),
    CommandSpec::new("content_center.remove", "Remove from Content Center", crate::checked!("content_center.remove", remove))
        .icon("delete")
        .noundo()
        .doc_only()
        .contract(&REMOVE_CONTRACT)
        .output(output_schema_for::<ContentCenterRemoved>)
        .params("id → removes the entry and its snapshot copy; designs already inserted from it keep their bodies"),
];

/// The index as stored: one format and the entries.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    format: String,
    #[serde(default)]
    entries: Vec<ContentCenterEntry>,
}

fn center_dir() -> Result<PathBuf> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::recovery::data_dir().map(|d| d.join("content-center")).ok_or_else(|| bad("", "the user data folder is not available"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        Err(bad("", "the Content Center needs the desktop app"))
    }
}

fn index_path(dir: &Path) -> PathBuf {
    dir.join("index.json")
}

fn parts_dir(dir: &Path) -> PathBuf {
    dir.join("parts")
}

/// An entry's snapshot must name a file below `parts`: no absolute path, no `..`, no empty part.
fn entry_file_ok(file: &str) -> bool {
    let path = Path::new(file);
    !file.is_empty()
        && file.len() <= 4096
        && path.is_relative()
        && path.components().all(|c| matches!(c, std::path::Component::Normal(_)))
        && path.components().next().and_then(|c| c.as_os_str().to_str()) == Some("parts")
}

fn read_index(dir: &Path, cmd: &str) -> Result<Index> {
    let path = index_path(dir);
    if !path.exists() {
        return Ok(Index { format: FORMAT.into(), entries: Vec::new() });
    }
    let text = std::fs::read_to_string(&path).map_err(|e| bad(cmd, format!("the Content Center index cannot be read: {e}")))?;
    let index: Index = serde_json::from_str(&text).map_err(|e| bad(cmd, format!("the Content Center index is damaged: {e}")))?;
    if index.format != FORMAT {
        return Err(bad(cmd, format!("the Content Center index has an unknown format `{}`", index.format)));
    }
    if index.entries.len() > MAX_ENTRIES {
        return Err(bad(cmd, "the Content Center index holds too many entries"));
    }
    if index.entries.iter().any(|e| !entry_file_ok(&e.file) || e.id.is_empty() || e.name.is_empty()) {
        return Err(bad(cmd, "the Content Center index names an entry it cannot use"));
    }
    Ok(index)
}

fn write_index(dir: &Path, index: &Index, cmd: &str) -> Result<()> {
    std::fs::create_dir_all(parts_dir(dir)).map_err(|e| bad(cmd, format!("the Content Center folder cannot be made: {e}")))?;
    let mut sorted = index.entries.clone();
    sorted.sort_by(|a, b| a.category.cmp(&b.category).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let sorted = Index { format: FORMAT.into(), entries: sorted };
    let bytes = serde_json::to_vec_pretty(&sorted).map_err(|e| bad(cmd, format!("the Content Center index cannot be written: {e}")))?;
    solidcraft_io::write_atomic(&index_path(dir), &bytes, true).map_err(|e| bad(cmd, format!("the Content Center index cannot be written: {e}")))
}

/// The snapshot's name: `part-` and the first 12 hex digits of the file's content hash, so the
/// same design published twice shares one copy.
fn snapshot_name(bytes: &[u8]) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("part-{:016x}.sc", hasher.finish())
}

fn clean(cmd: &str, what: &str, text: &str, max: usize) -> Result<String> {
    let text = text.trim();
    if text.len() > max || text.chars().any(char::is_control) {
        return Err(bad(cmd, format!("the {what} must be at most {max} bytes and hold no control characters")));
    }
    Ok(text.to_string())
}

fn listed(dir: &Path, e: &ContentCenterEntry) -> ContentCenterListed {
    let path = dir.join(&e.file);
    ContentCenterListed {
        id: e.id.clone(),
        name: e.name.clone(),
        category: e.category.clone(),
        description: e.description.clone(),
        tags: e.tags.clone(),
        parameters: e.parameters.clone(),
        path: path.to_string_lossy().into_owned(),
        bytes: e.bytes,
        source: e.source.clone(),
        present: path.exists(),
        builtin: false,
        family: String::new(),
        catalog: String::new(),
        standard: String::new(),
        system: String::new(),
    }
}

/// The category a built-in family is filed under: what a machinist looks for first.
/// The order the built-in categories are listed in: a screw before a nut before a washer, and the
/// parts a design published after all of them.
const BUILTIN_CATEGORIES: [&str; 5] = ["Bolts and screws", "Nuts", "Washers", "Pins", "Bearings"];

fn builtin_rank(category: &str) -> usize {
    BUILTIN_CATEGORIES.iter().position(|c| *c == category).unwrap_or(usize::MAX)
}

fn builtin_category(family: &str) -> &'static str {
    match family {
        "hex_nut" | "hex_nut_gost" | "hex_nut_thin_gost" | "hex_nut_inch" => "Nuts",
        "washer" | "washer_gost" | "washer_large_gost" | "washer_sae" | "washer_uss" => "Washers",
        "dowel_pin" | "dowel_pin_gost" => "Pins",
        "bearing" => "Bearings",
        _ => "Bolts and screws",
    }
}

/// The catalog of a built-in family: the standard it is tabled to.
fn builtin_catalog(family: &str) -> &'static str {
    if family.ends_with("_gost") || matches!(family, "hex_bolt_gost" | "socket_head_cap_screw_gost") {
        "GOST"
    } else if matches!(family, "hex_cap_screw_inch" | "hex_nut_inch" | "washer_sae" | "washer_uss") {
        "ASME"
    } else {
        "ISO"
    }
}

/// The built-in standard parts, listed beside the published ones. Their id is `builtin:` and the
/// family, and their parameters (sizes and lengths) come from `parts.library` when one is picked.
fn builtin_entries() -> Vec<ContentCenterListed> {
    crate::cmd::parts::families_table()
        .iter()
        .map(|(id, name, standard)| ContentCenterListed {
            id: format!("builtin:{id}"),
            name: (*name).to_string(),
            category: builtin_category(id).to_string(),
            description: (*standard).to_string(),
            tags: vec![(*standard).to_string(), builtin_catalog(id).to_string(), (*id).to_string()],
            parameters: Vec::new(),
            path: String::new(),
            bytes: 0,
            source: String::new(),
            present: true,
            builtin: true,
            family: (*id).to_string(),
            catalog: builtin_catalog(id).to_string(),
            standard: (*standard).to_string(),
            system: if crate::cmd::parts::family_is_inch(id) { "inch" } else { "metric" }.to_string(),
        })
        .collect()
}

/// Every category with its count: the built-in ones in their catalog order first, then the
/// published ones by name (uncategorized last).
fn categories(entries: &[ContentCenterListed]) -> Vec<ContentCenterCategory> {
    let mut names: Vec<String> = Vec::new();
    for e in entries {
        if !names.contains(&e.category) {
            names.push(e.category.clone());
        }
    }
    names.sort_by(|a, b| {
        builtin_rank(a).cmp(&builtin_rank(b)).then_with(|| a.is_empty().cmp(&b.is_empty())).then_with(|| a.cmp(b))
    });
    names
        .into_iter()
        .map(|name| ContentCenterCategory { entries: entries.iter().filter(|e| e.category == name).count(), name })
        .collect()
}

fn list(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "content_center.list";
    let request: ContentCenterListParams = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    let dir = center_dir()?;
    let index = read_index(&dir, cmd)?;
    let wanted = request.category.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let mut entries: Vec<ContentCenterListed> = builtin_entries()
        .into_iter()
        .filter(|e| wanted.is_none_or(|c| e.category == c))
        .collect();
    entries.extend(
        index
            .entries
            .iter()
            .filter(|e| wanted.is_none_or(|c| e.category == c))
            .map(|e| listed(&dir, e)),
    );
    entries.sort_by(|a, b| {
        b.builtin
            .cmp(&a.builtin)
            .then_with(|| builtin_rank(&a.category).cmp(&builtin_rank(&b.category)))
            .then_with(|| a.category.cmp(&b.category))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let listed_parts = ContentCenterListedParts { root: dir.to_string_lossy().into_owned(), categories: categories(&entries), entries };
    serde_json::to_value(listed_parts).map_err(|e| bad(cmd, e.to_string()))
}

fn publish(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "content_center.publish";
    let request: ContentCenterPublishParams = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (&request, s);
        return Err(bad(cmd, "the Content Center needs the desktop app"));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let source = match request.path.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
            Some(path) => path.to_string(),
            None => s.path.clone().ok_or_else(|| bad(cmd, "save this design before publishing it: the Content Center keeps a copy of its file"))?,
        };
        if !solidcraft_io::is_design_path(&source) {
            return Err(bad(cmd, "only a saved design file (.sc or .json) can be published"));
        }
        let bytes = std::fs::read(&source).map_err(|e| bad(cmd, format!("the design file cannot be read: {e}")))?;
        if bytes.len() > 256 * 1024 * 1024 {
            return Err(bad(cmd, "the design file is too large to publish (at most 256 MiB)"));
        }
        let doc = solidcraft_io::read_design(&bytes).map_err(|e| bad(cmd, format!("the design file cannot be read as a design: {e}")))?;
        let name = match request.name.as_deref() {
            Some(name) => clean(cmd, "name", name, 128)?,
            None => {
                let name = doc.name.trim();
                if name.is_empty() { file_stem(&source) } else { clean(cmd, "name", name, 128)? }
            }
        };
        if name.is_empty() {
            return Err(bad(cmd, "the part needs a name"));
        }
        let category = clean(cmd, "category", request.category.as_deref().unwrap_or(""), 64)?;
        let description = clean(cmd, "description", request.description.as_deref().unwrap_or(""), 512)?;
        if request.tags.len() > 10 {
            return Err(bad(cmd, "at most 10 tags are allowed"));
        }
        let mut tags = Vec::new();
        for tag in &request.tags {
            let tag = clean(cmd, "tag", tag, 32)?;
            if !tag.is_empty() && !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        let parameters: Vec<ContentCenterParameter> = doc
            .params
            .iter()
            .filter(|p| !p.model)
            .map(|p| ContentCenterParameter { name: p.name.clone(), expression: p.expr.clone(), unit: p.unit.clone() })
            .collect();
        let dir = center_dir()?;
        let mut index = read_index(&dir, cmd)?;
        let same = index.entries.iter().position(|e| e.name == name && e.category == category);
        if same.is_some() && !request.replace {
            return Err(bad(cmd, format!("an entry named `{name}` already exists in this category; set replace to update it")));
        }
        if same.is_none() && index.entries.len() >= MAX_ENTRIES {
            return Err(bad(cmd, format!("the Content Center holds its most, {MAX_ENTRIES} entries")));
        }
        let file = format!("parts/{}", snapshot_name(&bytes));
        std::fs::create_dir_all(parts_dir(&dir)).map_err(|e| bad(cmd, format!("the Content Center folder cannot be made: {e}")))?;
        let snapshot = dir.join(&file);
        if !snapshot.exists() {
            solidcraft_io::write_atomic(&snapshot, &bytes, false).map_err(|e| bad(cmd, format!("the part cannot be saved: {e}")))?;
        }
        let entry = ContentCenterEntry {
            id: format!("part-{}", &snapshot_name(&bytes)[5..17]),
            name,
            category,
            description,
            tags,
            parameters,
            file,
            bytes: bytes.len() as u64,
            source: source.clone(),
        };
        let (at, removed_file) = match same {
            Some(i) => {
                let old = index.entries[i].file.clone();
                // Keep the id, so a design that links this part keeps the link when it is
                // published again with the same name.
                let id = index.entries[i].id.clone();
                index.entries[i] = ContentCenterEntry { id, ..entry };
                (i, Some(old))
            }
            None => {
                if index.entries.iter().any(|e| e.id == entry.id) {
                    return Err(bad(cmd, "this design is already published under another name; publish it with replace, or change the design"));
                }
                index.entries.push(entry);
                (index.entries.len() - 1, None)
            }
        };
        write_index(&dir, &index, cmd)?;
        if let Some(old) = removed_file
            && old != index.entries[at].file
            && !index.entries.iter().any(|e| e.file == old)
        {
            let _ = std::fs::remove_file(dir.join(old));
        }
        let published = ContentCenterPublished { entry: listed(&dir, &index.entries[at]), entries: index.entries.len() };
        return serde_json::to_value(published).map_err(|e| bad(cmd, e.to_string()));
    }
}

fn file_stem(path: &str) -> String {
    Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("Part").trim().to_string()
}

/// Insert one of the built-in standard parts: `parts.insert` builds it in the design, with the
/// picked holes seating it exactly as the Insert Part dialog always did.
fn insert_builtin(s: &mut Session, request: &ContentCenterInsertParams, family: &str) -> Result<Value> {
    let cmd = "content_center.insert";
    if !crate::cmd::parts::families_table().iter().any(|f| f.0 == family) {
        return Err(bad(cmd, format!("there is no built-in part family `{family}`")));
    }
    let size = request.size.as_deref().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| bad(cmd, "a built-in part needs its size"))?;
    let mut q = json!({ "family": family, "size": size });
    if let Some(length) = request.length {
        if !length.is_finite() || length <= 0.0 || length > 1e6 {
            return Err(bad(cmd, "the length must be a positive number of millimetres"));
        }
        q["length"] = json!(length);
    }
    if let Some(at) = &request.at {
        if at.iter().flatten().any(|x| !x.is_finite() || x.abs() > 1e9) {
            return Err(bad(cmd, "the placement must be finite and under 1e9 mm"));
        }
        if !at.is_empty() {
            q["at"] = json!(at);
        }
    }
    if let Some(point) = request.point {
        if point.iter().any(|x| !x.is_finite() || x.abs() > 1e9) {
            return Err(bad(cmd, "the placement must be finite and under 1e9 mm"));
        }
        q["point"] = json!(point);
        q["direction"] = json!(request.direction.unwrap_or([0.0, 0.0, 1.0]));
    }
    if request.flip {
        q["flip"] = json!(true);
    }
    if let Some(material) = request.material.as_deref().map(str::trim).filter(|m| !m.is_empty()) {
        q["material"] = json!(clean(cmd, "material", material, 128)?);
    }
    if let Some(name) = request.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        q["name"] = json!(clean(cmd, "name", name, 128)?);
    }
    let spec = super::find_command("parts.insert").ok_or_else(|| bad(cmd, "parts.insert is unavailable"))?;
    let result = spec.run_nested(s, &q)?;
    serde_json::to_value(ContentCenterInserted { entry: request.id.trim().to_string(), result }).map_err(|e| bad(cmd, e.to_string()))
}

fn insert(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "content_center.insert";
    let request: ContentCenterInsertParams = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    let id = request.id.trim().to_string();
    if id.is_empty() {
        return Err(bad(cmd, "an entry id is required"));
    }
    if let Some(family) = id.strip_prefix("builtin:") {
        return insert_builtin(s, &request, family);
    }
    let dir = center_dir()?;
    let index = read_index(&dir, cmd)?;
    let entry = index.entries.iter().find(|e| e.id == request.id.trim()).ok_or_else(|| bad(cmd, format!("there is no Content Center entry `{}`", request.id)))?;
    let path = dir.join(&entry.file);
    if !path.exists() {
        return Err(bad(cmd, format!("the snapshot of `{}` is missing: {}", entry.name, path.display())));
    }
    let path = path.to_string_lossy().into_owned();
    let mut link = json!({ "path": path, "reuse": request.reuse });
    if let Some(name) = request.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        link["name"] = json!(clean(cmd, "name", name, 128)?);
    }
    if let Some(parent) = request.parent.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        link["parent"] = json!(parent);
    }
    if let Some(translate) = request.translate {
        if translate.iter().any(|x| !x.is_finite() || x.abs() > 1e9) {
            return Err(bad(cmd, "the placement must be finite and under 1e9 mm"));
        }
        link["translate"] = json!(translate);
    }
    let spec = super::find_command("component.insert_design").ok_or_else(|| bad(cmd, "component.insert_design is unavailable"))?;
    let result = spec.run_nested(s, &link)?;
    serde_json::to_value(ContentCenterInserted { entry: entry.id.clone(), result }).map_err(|e| bad(cmd, e.to_string()))
}

fn remove(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "content_center.remove";
    let request: ContentCenterRemoveParams = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e.to_string()))?;
    let dir = center_dir()?;
    let mut index = read_index(&dir, cmd)?;
    let at = index.entries.iter().position(|e| e.id == request.id.trim()).ok_or_else(|| bad(cmd, format!("there is no Content Center entry `{}`", request.id)))?;
    let gone = index.entries.remove(at);
    write_index(&dir, &index, cmd)?;
    if !index.entries.iter().any(|e| e.file == gone.file) {
        let snapshot = dir.join(&gone.file);
        if snapshot.exists() && entry_file_ok(&gone.file) {
            let _ = std::fs::remove_file(snapshot);
        }
    }
    serde_json::to_value(ContentCenterRemoved { id: gone.id, removed: true, entries: index.entries.len() }).map_err(|e| bad(cmd, e.to_string()))
}

