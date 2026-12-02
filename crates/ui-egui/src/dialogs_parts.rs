//! Insert Part: the standard parts library (screws, bolts, nuts, washers, set screws, pins,
//! bearings) by family, size and length, with the size's table values and a picture of the part.
//! Picking a hole (its wall or rim) seats the part in it with a rigid joint, and picking several
//! seats the same part in each; without one the part goes at the origin. The live preview shows it
//! placed.

use crate::ui_kit::{choice_row, text_row};
use egui::vec2;
use serde_json::{Value, json};
use solidcraft_engine::{Sel, Session};

use crate::SolveApp;
use crate::dialogs::{Kind, combo, form_row};
use crate::selection::{EDGES, FACES, SelInput};
use solidcraft_theme::Tokens;

/// One family of the library.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub id: String,
    pub name: String,
    pub standard: String,
    /// `metric` or `inch`: the Unit system list shows the families of one at a time.
    pub system: String,
    /// Size names and their table rows.
    pub sizes: Vec<(String, Value)>,
    pub lengths: Option<Vec<f64>>,
}

/// The library as `parts.library` gives it.
pub fn families(v: &Value) -> Vec<Family> {
    v.get("families")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| {
            let id = f.get("family")?.as_str()?.to_string();
            let sizes = f
                .get("sizes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|s| Some((s.get("size")?.as_str().map(str::to_string).or_else(|| s.get("size").map(Value::to_string))?, s.clone())))
                .collect();
            Some(Family {
                name: f.get("name").and_then(Value::as_str).unwrap_or(&id).to_string(),
                standard: f.get("standard").and_then(Value::as_str).unwrap_or("").to_string(),
                system: f.get("system").and_then(Value::as_str).unwrap_or("metric").to_string(),
                sizes,
                lengths: f.get("lengths").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()),
                id,
            })
        })
        .collect()
}

/// A family's name in the user's language, by its id in the library: the library's own (English)
/// name for a family the catalogs don't know.
pub(crate) fn family_name(f: &Family) -> String {
    let id = format!("parts.family.{}", f.id);
    match solidcraft_ui_text::tr(&id) {
        shown if shown == id => f.name.clone(),
        shown => shown.to_string(),
    }
}

/// The Unit system list: each system's id in the library and its label.
const SYSTEMS: [(&str, &str); 2] = [("metric", "Metric"), ("inch", "Inch")];

/// Which collection the dialog shows: the library built into the program, or the parts people
/// published to the Content Center.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Standard,
    Mine,
}

/// A published part, as `content_center.list` gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CcItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub tags: Vec<String>,
    /// Name, expression and unit of each user parameter it was published with.
    pub parameters: Vec<(String, String, String)>,
    pub file: String,
    pub bytes: u64,
    pub source: String,
    pub present: bool,
}

/// The publish form under the Content Center tab.
#[derive(Clone, Debug, Default)]
pub struct PublishForm {
    pub open: bool,
    pub name: String,
    pub category: String,
    pub description: String,
    pub replace: bool,
}

#[derive(Clone, Debug)]
pub struct Pt {
    pub family: usize,
    pub size: usize,
    /// Index into the family's lengths (none: the default length).
    pub length: Option<usize>,
    pub name: String,
    /// The (family, size, length) the picture shows (the texture is kept in egui's memory).
    pub picture: Option<(usize, usize, Option<usize>)>,
    /// The library, read once.
    pub lib: Option<Vec<Family>>,
    /// Turned over where it sits (the command's `flip`): for a screw that a pick seats upside
    /// down, as one on the outer edge of a counterbore's floor does.
    pub flip: bool,
    /// The standard parts, or the Content Center's published parts.
    pub tab: Tab,
    /// The published parts, read once. `None` until the tab is opened or the list is refreshed.
    pub cc: Option<Vec<CcItem>>,
    /// Every category and its count, as the last read gave them.
    pub categories: Vec<(String, usize)>,
    /// The search over names, ids, descriptions and tags.
    pub cc_search: String,
    /// The category the list is narrowed to; `None` is every category.
    pub cc_category: Option<String>,
    /// The entry picked in the list.
    pub cc_selected: Option<String>,
    /// What the last publish, removal or read said.
    pub cc_note: Option<String>,
    /// Wait for a second click before removing the picked entry.
    pub cc_confirm_remove: bool,
    /// The publish form.
    pub publish: PublishForm,
}

impl Default for Pt {
    fn default() -> Self {
        Pt {
            family: 0,
            size: 0,
            length: None,
            name: String::new(),
            picture: None,
            lib: None,
            flip: false,
            tab: Tab::Standard,
            cc: None,
            categories: Vec::new(),
            cc_search: String::new(),
            cc_category: None,
            cc_selected: None,
            cc_note: None,
            cc_confirm_remove: false,
            publish: PublishForm::default(),
        }
    }
}

/// The dialog for Insert Part and the Content Center.
pub fn start(app: &SolveApp, id: &str) -> Option<(Kind, Vec<SelInput>)> {
    // Standard Parts itself only lists the library: started from the app it opens the dialog
    // that shows it (#8735), which did nothing before.
    let (tab, publishing) = match id {
        "parts.fastener" | "parts.insert" | "parts.library" => (Tab::Standard, false),
        "content_center.list" => (Tab::Mine, false),
        "content_center.publish" => (Tab::Mine, true),
        _ => return None,
    };
    let mut pt = Pt::default();
    pt.tab = tab;
    if tab == Tab::Mine {
        pt.publish.name = app.session.doc.name.clone();
        pt.publish.category = pt.cc_category.clone().unwrap_or_default();
        pt.publish.open = publishing && app.session.path.is_some();
    }
    let inputs = match tab {
        Tab::Standard => vec![SelInput::new("parts.holes", FACES | EDGES, true)],
        Tab::Mine => Vec::new(),
    };
    Some((Kind::Part(pt), inputs))
}

fn library(app: &mut SolveApp) -> Vec<Family> {
    app.session.execute("parts.library", &json!({})).map(|v| families(&v)).unwrap_or_default()
}

/// The insert command's parameters for the hole picks: one part seated in each.
pub fn insert_params(lib: &[Family], k: &Pt, holes: &[Sel]) -> Result<Value, String> {
    let f = lib.get(k.family).ok_or("the parts library is empty")?;
    let (size, _) = f.sizes.get(k.size).ok_or("pick a size")?;
    let mut p = json!({"family": f.id, "size": size});
    if let Some(l) = k.length.and_then(|i| f.lengths.as_ref().and_then(|ls| ls.get(i))) {
        p["length"] = json!(l);
    }
    let at: Vec<Value> = holes
        .iter()
        .filter_map(|h| match h {
            Sel::Face { point, .. } | Sel::Edge { point, .. } => Some(json!([point.x, point.y, point.z])),
            _ => None,
        })
        .collect();
    match at.len() {
        0 => {
            p["point"] = json!([0.0, 0.0, 0.0]);
            p["direction"] = json!([0.0, 0.0, 1.0]);
        }
        // One hole keeps the single pick's form.
        1 => p["at"] = at.into_iter().next().unwrap_or(Value::Null),
        _ => p["at"] = Value::Array(at),
    }
    // Flipped, the part turns over where it sits: in each hole picked, or at the origin.
    if k.flip {
        p["flip"] = json!(true);
    }
    if !k.name.trim().is_empty() {
        p["name"] = json!(k.name.trim());
    }
    Ok(p)
}

/// A length (mm) of a part of the family: in fractional inches for an inch family, in the
/// design's units otherwise.
pub(crate) fn length_label(app: &SolveApp, family: &str, mm: f64) -> String {
    solidcraft_engine::cmd::part_length_label(family, mm).unwrap_or_else(|| crate::prefs::show_mm(app, mm, 1))
}

/// Where the Length list opens for a size: the index of the length an insert of it gets when
/// none is asked for, which `parts.library` reports beside the size's table values. The list
/// carries no item of its own for it, so a size whose default is missing opens on the first.
fn default_length(f: &Family, size: usize, lengths: &[f64]) -> usize {
    f.sizes
        .get(size)
        .and_then(|(_, row)| row.get("default_length"))
        .and_then(Value::as_f64)
        .and_then(|d| lengths.iter().position(|l| (*l - d).abs() < 1e-9))
        .unwrap_or(0)
}

/// A picture of the part alone.
fn picture(p: &Value) -> Option<egui::ColorImage> {
    let mut s = Session::default();
    let mut q = p.clone();
    if let Value::Object(m) = &mut q {
        // The picture shows the part itself, head up.
        m.remove("flip");
        m.remove("at");
        m.insert("point".into(), json!([0.0, 0.0, 0.0]));
        m.insert("direction".into(), json!([0.0, 0.0, 1.0]));
    }
    s.execute("parts.insert", &q).ok()?;
    crate::home::thumbnail(&s)
}

/// The dialog's rows.
pub fn rows(app: &mut SolveApp, ui: &mut egui::Ui, k: &mut Pt, inputs: &[SelInput]) -> bool {
    let mut tab = usize::from(k.tab == Tab::Mine);
    let was = tab;
    let labels = [solidcraft_ui_text::tr("Standard parts"), solidcraft_ui_text::tr("Content Center")];
    let refs: Vec<&str> = labels.to_vec();
    choice_row(ui, "Source", "pt_source", &mut tab, &refs);
    if tab != was {
        k.tab = if tab == 0 { Tab::Standard } else { Tab::Mine };
        k.cc_note = None;
    }
    if k.tab == Tab::Mine {
        return mine_rows(app, ui, k);
    }
    standard_rows(app, ui, k, inputs)
}

fn standard_rows(app: &mut SolveApp, ui: &mut egui::Ui, k: &mut Pt, inputs: &[SelInput]) -> bool {
    let t = Tokens::get();
    let lib = match &k.lib {
        Some(l) => l.clone(),
        None => {
            let l = library(app);
            k.lib = Some(l.clone());
            l
        }
    };
    if lib.is_empty() {
        ui.vertical(|ui| {
            crate::ui_kit::text(
                ui,
                solidcraft_ui_text::tr_label("the parts library is not available"),
                crate::ui_kit::Text::Note("parts_unavailable"),
            );
        });
        return false;
    }
    // The Unit system list picks metric or inch; Type lists that system's families. The system
    // shown is the chosen family's, so a new system moves the choice to its first family.
    let current = lib.get(k.family).map_or("metric", |f| f.system.as_str());
    let mut system = SYSTEMS.iter().position(|s| s.0 == current).unwrap_or(0);
    let was_system = system;
    choice_row(ui, "Unit system", "pt_system", &mut system, &SYSTEMS.map(|s| s.1));
    let system_id = SYSTEMS.get(system).map_or("metric", |s| s.0);
    if system != was_system
        && let Some(first) = lib.iter().position(|f| f.system == system_id)
    {
        k.family = first;
        k.size = 0;
        k.length = None;
    }
    let shown: Vec<usize> = (0..lib.len()).filter(|i| lib.get(*i).is_some_and(|f| f.system == system_id)).collect();
    let names: Vec<String> = shown
        .iter()
        .filter_map(|i| lib.get(*i))
        .map(|f| if f.standard.is_empty() { family_name(f) } else { format!("{} ({})", family_name(f), f.standard) })
        .collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut pick = shown.iter().position(|i| *i == k.family).unwrap_or(0);
    let before = pick;
    choice_row(ui, "Type", "pt_family", &mut pick, &refs);
    if pick != before
        && let Some(i) = shown.get(pick)
    {
        k.family = *i;
        k.size = 0;
        k.length = None;
    }
    let Some(f) = lib.get(k.family) else { return false };
    let sizes: Vec<&str> = f.sizes.iter().map(|s| s.0.as_str()).collect();
    let was_size = k.size;
    choice_row(ui, "Size", "pt_size", &mut k.size, &sizes);
    // Each size has a default length of its own, so a new size resolves the Length list again.
    if k.size != was_size {
        k.length = None;
    }
    if let Some(ls) = &f.lengths {
        let labels: Vec<String> = ls.iter().map(|l| length_label(app, &f.id, *l)).collect();
        let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
        let mut i = k.length.unwrap_or_else(|| default_length(f, k.size, ls));
        form_row(ui, "Length", |ui| {
            combo(ui, "pt_len", &refs, &mut i);
            k.length = Some(i);
        });
    }
    if crate::ui_kit::checkbox_row(ui, "pt_flip", "Flip", k.flip) {
        k.flip = !k.flip;
    }
    text_row(ui, "Name", &mut k.name, solidcraft_ui_text::tr("parts.automatic_name"));
    // The part, and its table values.
    let key = (k.family, k.size, k.length);
    let tex_id = egui::Id::unique("sc_part_picture");
    if k.picture != Some(key) {
        let tex = insert_params(&lib, k, &[])
            .ok()
            .and_then(|p| picture(&p))
            .map(|img| ui.ctx().load_texture("sc_part_picture", img, egui::TextureOptions::LINEAR));
        ui.data_mut(|d| match tex {
            Some(t) => {
                d.insert_temp(tex_id, t);
            }
            None => d.remove::<egui::TextureHandle>(tex_id),
        });
        k.picture = Some(key);
    }
    ui.vertical(|ui| match ui.data(|d| d.get_temp::<egui::TextureHandle>(tex_id)) {
        Some(tx) => {
            ui.add(egui::Image::new(&tx).fit_to_exact_size(vec2(180.0, 112.0)).corner_radius(t.radius_sm));
        }
        None => {
            crate::ui_kit::text(ui, solidcraft_ui_text::tr_label("no picture"), crate::ui_kit::Text::Note("parts_picture"));
        }
    });
    if let Some((_, row)) = f.sizes.get(k.size)
        && let Some(o) = row.as_object()
    {
        // `default_length` picks the Length list's opening value; it is not a dimension.
        for (key, v) in o.iter().filter(|(key, _)| !matches!(key.as_str(), "size" | "default_length")) {
            let label = dimension_label(key).map_or_else(|| key.replace('_', " "), str::to_string);
            form_row(ui, &label, |ui| {
                crate::ui_kit::text(
                    ui,
                    &v.as_f64().map(|x| crate::prefs::show_mm(app, x, 1)).unwrap_or_else(|| v.to_string()),
                    crate::ui_kit::Text::Cell,
                );
            });
        }
    }
    if inputs.first().is_some_and(|i| i.items.is_empty()) {
        ui.vertical(|ui| {
            crate::ui_kit::text(ui, solidcraft_ui_text::tr("parts.placement_hint"), crate::ui_kit::Text::Note("parts_placement"));
        });
    }
    false
}

/// The Content Center's entries and categories, from a `content_center.list` reply.
fn parse_center(v: &Value) -> (Vec<CcItem>, Vec<(String, usize)>) {
    let items = v
        .get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some(CcItem {
                id: e.get("id")?.as_str()?.to_string(),
                name: e.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                category: e.get("category").and_then(Value::as_str).unwrap_or("").to_string(),
                description: e.get("description").and_then(Value::as_str).unwrap_or("").to_string(),
                tags: e.get("tags").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect(),
                parameters: e
                    .get("parameters")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|p| {
                        Some((
                            p.get("name")?.as_str()?.to_string(),
                            p.get("expression").and_then(Value::as_str).unwrap_or("").to_string(),
                            p.get("unit").and_then(Value::as_str).unwrap_or("").to_string(),
                        ))
                    })
                    .collect(),
                file: e.get("path").and_then(Value::as_str).unwrap_or("").to_string(),
                bytes: e.get("bytes").and_then(Value::as_u64).unwrap_or(0),
                source: e.get("source").and_then(Value::as_str).unwrap_or("").to_string(),
                present: e.get("present").and_then(Value::as_bool).unwrap_or(false),
            })
        })
        .collect();
    let categories = v
        .get("categories")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| Some((c.get("name").and_then(Value::as_str).unwrap_or("").to_string(), c.get("entries").and_then(Value::as_u64).unwrap_or(0) as usize)))
        .collect();
    (items, categories)
}

fn read_center(app: &mut SolveApp) -> (Vec<CcItem>, Vec<(String, usize)>, Option<String>) {
    match app.session.execute("content_center.list", &json!({})) {
        Ok(v) => {
            let (items, categories) = parse_center(&v);
            (items, categories, None)
        }
        Err(error) => (Vec::new(), Vec::new(), Some(error.to_string())),
    }
}

/// The Content Center tab: a search, the categories, the published parts, their details, and
/// publishing a copy of the design that is open.
fn mine_rows(app: &mut SolveApp, ui: &mut egui::Ui, k: &mut Pt) -> bool {
    if k.cc.is_none() {
        let (items, categories, error) = read_center(app);
        k.cc = Some(items);
        k.categories = categories;
        if let Some(error) = error {
            k.cc_note = Some(error);
        }
    }
    let saved = app.session.path.is_some();
    let mut refresh = false;
    ui.horizontal(|ui| {
        let r = crate::ui_kit::button(ui, solidcraft_ui_text::tr_label("Refresh"), crate::ui_kit::Button::Normal);
        crate::scenario::publish_handle("cc:refresh", r.rect.center());
        if r.clicked() {
            refresh = true;
        }
        let p = crate::ui_kit::button(ui, solidcraft_ui_text::tr_label("Publish this design…"), crate::ui_kit::Button::Enabled(saved));
        crate::scenario::publish_handle("cc:publish", p.rect.center());
        if p.clicked() {
            k.publish.name = app.session.doc.name.clone();
            k.publish.category = k.cc_category.clone().unwrap_or_default();
            k.publish.open = true;
            k.cc_note = None;
        }
        if !saved {
            crate::ui_kit::text(ui, solidcraft_ui_text::tr_label("Save this design to publish it"), crate::ui_kit::Text::Note("cc_save"));
        }
    });
    if refresh {
        let (items, categories, error) = read_center(app);
        k.cc = Some(items);
        k.categories = categories;
        k.cc_selected = None;
        k.cc_confirm_remove = false;
        if let Some(error) = error {
            k.cc_note = Some(error);
        }
    }
    if k.publish.open {
        publish_rows(app, ui, k);
    }
    if let Some(note) = &k.cc_note {
        crate::ui_kit::text(ui, note, crate::ui_kit::Text::Report("cc_note", false));
    }
    text_row(ui, "Search parts", &mut k.cc_search, solidcraft_ui_text::tr("Name, category or tag"));
    let mut pick_cat = match &k.cc_category {
        None => 0,
        Some(name) => k.categories.iter().position(|(c, _)| c == name).map_or(0, |i| i + 1),
    };
    let mut cat_labels: Vec<String> = vec![solidcraft_ui_text::tr("All categories").to_string()];
    cat_labels.extend(k.categories.iter().map(|(name, count)| {
        if name.is_empty() { format!("{} ({count})", solidcraft_ui_text::tr("Uncategorized")) } else { format!("{name} ({count})") }
    }));
    let refs: Vec<&str> = cat_labels.iter().map(String::as_str).collect();
    let was_cat = pick_cat;
    choice_row(ui, "Category", "cc_category", &mut pick_cat, &refs);
    if pick_cat != was_cat {
        k.cc_category = pick_cat.checked_sub(1).and_then(|i| k.categories.get(i)).map(|(name, _)| name.clone());
        k.cc_selected = None;
    }
    let wanted = k.cc_category.clone();
    let query = k.cc_search.trim().to_lowercase();
    let items: Vec<CcItem> = k
        .cc
        .clone()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| wanted.as_ref().is_none_or(|c| &i.category == c))
        .filter(|i| {
            query.is_empty()
                || i.name.to_lowercase().contains(&query)
                || i.id.contains(&query)
                || i.description.to_lowercase().contains(&query)
                || i.category.to_lowercase().contains(&query)
                || i.tags.iter().any(|t| t.to_lowercase().contains(&query))
        })
        .collect();
    if items.is_empty() {
        let message = if k.cc.as_ref().is_some_and(Vec::is_empty) {
            "No parts have been published yet. Publish this design to add one."
        } else {
            "No parts match the search."
        };
        crate::ui_kit::text(ui, solidcraft_ui_text::tr_label(message), crate::ui_kit::Text::Note("cc_empty"));
    }
    let row_height = crate::ui_kit::row_height();
    crate::ui_kit::list_frame(ui, "cc_entries", |ui| {
        egui::ScrollArea::vertical().id_salt("cc_entries").max_height(row_height * 6.0).show_rows(ui, row_height, items.len(), |ui, range| {
            for index in range {
                let Some(item) = items.get(index) else { continue };
                ui.horizontal(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    let label = if item.category.is_empty() {
                        item.name.clone()
                    } else {
                        format!("{} — {}", item.name, item.category)
                    };
                    let button = crate::ui_kit::list_picker(ui, &item.id, &label, k.cc_selected.as_deref() == Some(item.id.as_str()));
                    crate::scenario::publish_handle(&format!("cc:entry:{index}"), button.rect.center());
                    if button.clicked() {
                        k.cc_selected = Some(item.id.clone());
                        k.cc_confirm_remove = false;
                    }
                });
            }
        });
    });
    let picked = k.cc_selected.clone().and_then(|id| k.cc.as_ref()?.iter().find(|i| i.id == id).cloned());
    let Some(item) = picked else {
        return false;
    };
    ui.separator();
    crate::ui_kit::text(ui, &item.name, crate::ui_kit::Text::Report("cc_name", false));
    let category = if item.category.is_empty() { solidcraft_ui_text::tr("Uncategorized").to_string() } else { item.category.clone() };
    crate::ui_kit::text(ui, &format!("{category} · {:.1} KB", item.bytes as f64 / 1024.0), crate::ui_kit::Text::Note("cc_size"));
    if !item.description.is_empty() {
        crate::ui_kit::text(ui, &item.description, crate::ui_kit::Text::Note("cc_description"));
    }
    if !item.tags.is_empty() {
        crate::ui_kit::text(ui, &item.tags.join(", "), crate::ui_kit::Text::Note("cc_tags"));
    }
    for (name, expression, unit) in &item.parameters {
        form_row(ui, name, |ui| crate::ui_kit::text(ui, format!("{expression} {unit}").trim(), crate::ui_kit::Text::Cell));
    }
    if !item.present {
        crate::ui_kit::text(ui, solidcraft_ui_text::tr_label("The saved copy of this part is missing. Publish the design again."), crate::ui_kit::Text::Note("cc_missing"));
    }
    text_row(ui, "Name", &mut k.name, "");
    crate::ui_kit::text(
        ui,
        solidcraft_ui_text::tr_label("OK places the picked part as a linked component, with its history and parameters."),
        crate::ui_kit::Text::Note("cc_insert_note"),
    );
    let mut remove = false;
    let label = if k.cc_confirm_remove {
        format!("{} “{}”?", solidcraft_ui_text::tr("Delete"), item.name)
    } else {
        solidcraft_ui_text::tr("Delete from Content Center").to_string()
    };
    let d = crate::ui_kit::button(ui, &label, crate::ui_kit::Button::Normal);
    crate::scenario::publish_handle("cc:delete", d.rect.center());
    if d.clicked() {
        if k.cc_confirm_remove {
            remove = true;
        } else {
            k.cc_confirm_remove = true;
        }
    }
    if remove {
        k.cc_note = Some(match app.run("content_center.remove", json!({"id": item.id})) {
            Ok(_) => {
                k.cc = None;
                k.cc_selected = None;
                solidcraft_ui_text::tr("Removed from the Content Center.").to_string()
            }
            Err(error) => error,
        });
    }
    false
}

/// The publish form: the name, category and description of the copy, and whether it replaces an
/// entry of the same name.
fn publish_rows(app: &mut SolveApp, ui: &mut egui::Ui, k: &mut Pt) {
    ui.separator();
    crate::ui_kit::text(ui, solidcraft_ui_text::tr_label("Publish a copy of this design"), crate::ui_kit::Text::Report("cc_publish_title", false));
    text_row(ui, "Name", &mut k.publish.name, "");
    text_row(ui, "Category", &mut k.publish.category, solidcraft_ui_text::tr("Uncategorized"));
    text_row(ui, "Description", &mut k.publish.description, "");
    if crate::ui_kit::checkbox_row(ui, "cc_replace", "Replace the entry of this name", k.publish.replace) {
        k.publish.replace = !k.publish.replace;
    }
    let mut publish = false;
    let mut cancel = false;
    ui.horizontal(|ui| {
        let ok = crate::ui_kit::button(
            ui,
            solidcraft_ui_text::tr_label("Publish"),
            crate::ui_kit::Button::Enabled(!k.publish.name.trim().is_empty()),
        );
        crate::scenario::publish_handle("cc:publish-confirm", ok.rect.center());
        if ok.clicked() {
            publish = true;
        }
        let no = crate::ui_kit::button(ui, solidcraft_ui_text::tr_label("Cancel"), crate::ui_kit::Button::Normal);
        crate::scenario::publish_handle("cc:publish-cancel", no.rect.center());
        if no.clicked() {
            cancel = true;
        }
    });
    if cancel {
        k.publish.open = false;
        k.publish.replace = false;
    }
    if publish {
        let params = json!({
            "name": k.publish.name.trim(),
            "category": k.publish.category.trim(),
            "description": k.publish.description.trim(),
            "replace": k.publish.replace,
        });
        k.cc_note = Some(match app.run("content_center.publish", params) {
            Ok(result) => {
                let name = result.get("entry").and_then(|e| e.get("name")).and_then(Value::as_str).unwrap_or("").to_string();
                k.cc = None;
                k.cc_selected = None;
                k.publish.open = false;
                k.publish.replace = false;
                format!("{} “{name}”", solidcraft_ui_text::tr("Published"))
            }
            Err(error) => error,
        });
    }
}

/// The commands OK runs.
pub fn commands(app: &SolveApp, k: &Pt, inputs: &[SelInput]) -> Result<Vec<(String, Value)>, String> {
    if k.tab == Tab::Mine {
        return content_center_commands(app, k, inputs);
    }
    let lib = match &k.lib {
        Some(l) => l.clone(),
        None => app.session.scratch().execute("parts.library", &json!({})).map(|v| families(&v)).unwrap_or_default(),
    };
    let p = insert_params(&lib, k, inputs.first().map_or(&[][..], |i| &i.items))?;
    // The toolbar's command when the engine has it (same parameters).
    let id = if solidcraft_engine::find_command("parts.fastener").is_some() { "parts.fastener" } else { "parts.insert" };
    Ok(vec![(id.into(), p)])
}

/// OK on the Content Center tab: `content_center.insert` for the picked part, once at the origin
/// or once at each picked point.
fn content_center_commands(app: &SolveApp, k: &Pt, inputs: &[SelInput]) -> Result<Vec<(String, Value)>, String> {
    if k.publish.open {
        return Err("finish publishing the design first, or cancel".into());
    }
    let items = match &k.cc {
        Some(items) => items.clone(),
        None => parse_center(&app.session.scratch().execute("content_center.list", &json!({})).map_err(|e| e.to_string())?).0,
    };
    let id = k.cc_selected.clone().ok_or("pick a part from the Content Center")?;
    let item = items.into_iter().find(|i| i.id == id).ok_or("the picked part is not in the Content Center")?;
    if !item.present {
        return Err("the saved copy of this part is missing: publish the design again".into());
    }
    let at: Vec<[f64; 3]> = inputs
        .first()
        .map(|i| i.items.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter_map(|pick| match pick {
            Sel::Face { point, .. } | Sel::Edge { point, .. } => Some([point.x, point.y, point.z]),
            _ => None,
        })
        .collect();
    program::build(&item, k, &at)
}

/// Where the picked part goes: one command at the origin, or one at each picked point.
mod program {
    use super::{CcItem, Pt};
    use serde_json::{Value, json};

    pub(super) fn build(item: &CcItem, k: &Pt, at: &[[f64; 3]]) -> Result<Vec<(String, Value)>, String> {
        let name = k.name.trim();
        let mut out = Vec::new();
        if at.is_empty() {
            let mut p = json!({ "id": item.id });
            if !name.is_empty() {
                p["name"] = json!(name);
            }
            out.push(("content_center.insert".to_string(), p));
        } else {
            for point in at {
                let mut p = json!({ "id": item.id, "translate": point });
                // Several parts of one name would read alike in the Browser: name them only
                // where one part goes in.
                if at.len() == 1 && !name.is_empty() {
                    p["name"] = json!(name);
                }
                out.push(("content_center.insert".to_string(), p));
            }
        }
        Ok(out)
    }
}

/// The message a size's dimension is labelled with, by its key in the library: "Head height",
/// not `head_height`. A key the library adds later shows as it is until it has one here.
fn dimension_label(key: &str) -> Option<&'static str> {
    Some(match key {
        "across_flats" => "parts.dimension.across_flats",
        "bore" => "parts.dimension.bore",
        "d" => "parts.dimension.d",
        "head_diameter" => "parts.dimension.head_diameter",
        "head_height" => "parts.dimension.head_height",
        "height" => "parts.dimension.height",
        "inner" => "parts.dimension.inner",
        "outer" => "parts.dimension.outer",
        "pitch" => "parts.dimension.pitch",
        "socket" => "parts.dimension.socket",
        "socket_depth" => "parts.dimension.socket_depth",
        "thickness" => "parts.dimension.thickness",
        "width" => "parts.dimension.width",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use solidcore_record::Vec3;

    fn lib() -> Vec<Family> {
        families(&json!({"families": [
            {"family": "socket_head_cap_screw", "name": "Socket Head Cap Screw", "standard": "ISO 4762",
             "sizes": [{"size": "M5", "head_diameter": 8.5, "default_length": 16},
                       {"size": "M6", "head_diameter": 10, "default_length": 20}], "lengths": [10, 16, 20]},
            {"family": "bearing", "name": "Deep Groove Ball Bearing", "standard": "", "sizes": [{"size": "608", "bore": 8}], "lengths": null},
        ]}))
    }

    #[test]
    fn library_rows_parse() {
        let l = lib();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].sizes[1].0, "M6");
        assert_eq!(l[0].lengths.as_deref(), Some(&[10.0, 16.0, 20.0][..]));
        assert!(l[1].lengths.is_none());
    }

    /// The library's families are named in the user's language, and a family the catalogs
    /// don't know keeps the library's name.
    #[test]
    fn family_names_follow_the_language() {
        crate::i18n::install();
        let l = families(&solidcraft_engine::Session::default().execute("parts.library", &json!({})).unwrap());
        assert!(l.len() >= 7, "{}", l.len());
        let _german = solidcraft_ui_text::scope("de");
        for f in &l {
            assert_ne!(family_name(f), f.name, "{}", f.id);
        }
        let unknown =
            Family { id: "spring".into(), name: "Spring".into(), standard: String::new(), system: "metric".into(), sizes: vec![], lengths: None };
        assert_eq!(family_name(&unknown), "Spring");
    }

    /// The Length list is lengths only: it opens on the size's default rather than on an item
    /// called “Default”, and a size that reports none opens on the first length.
    #[test]
    fn the_length_list_opens_on_the_size_s_default() {
        let l = lib();
        let ls = l[0].lengths.clone().unwrap_or_default();
        assert_eq!(default_length(&l[0], 0, &ls), 1, "M5 opens on 16");
        assert_eq!(default_length(&l[0], 1, &ls), 2, "M6 opens on 20");
        assert_eq!(default_length(&l[1], 0, &ls), 0, "a size without one opens on the first length");
        assert_eq!(default_length(&l[0], 99, &ls), 0, "so does a size that is not there");
    }

    /// A hole pick seats the part (`at`), several picks seat it in each hole (#9341); without one
    /// it goes to the origin along Z.
    #[test]
    fn insert_params_for_picks() {
        let l = lib();
        let k = Pt { family: 0, size: 1, length: Some(2), ..Pt::default() };
        let hole = Sel::Face { body: "Body1".into(), index: 3, point: Vec3::new(5.0, 0.0, 10.0) };
        let p = insert_params(&l, &k, std::slice::from_ref(&hole)).unwrap();
        assert_eq!(p, json!({"family": "socket_head_cap_screw", "size": "M6", "length": 20.0, "at": [5.0, 0.0, 10.0]}));
        let rim = Sel::Edge { body: "Body1".into(), index: 7, point: Vec3::new(25.0, 0.0, 10.0) };
        let p = insert_params(&l, &k, &[hole, rim]).unwrap();
        assert_eq!(p["at"], json!([[5.0, 0.0, 10.0], [25.0, 0.0, 10.0]]));
        assert!(p.get("point").is_none());
        let k = Pt { family: 1, name: "Front bearing".into(), ..Pt::default() };
        let p = insert_params(&l, &k, &[]).unwrap();
        assert_eq!(p["point"], json!([0.0, 0.0, 0.0]));
        assert_eq!(p["name"], "Front bearing");
        assert!(p.get("length").is_none());
        assert!(insert_params(&[], &k, &[]).is_err());
    }

    /// #16688: Flip turns the part over where it sits, in a hole picked and at the origin.
    /// Unticked, the command is not asked to flip.
    #[test]
    fn flip_turns_the_part_over_where_it_sits() {
        let l = lib();
        let hole = Sel::Face { body: "Body1".into(), index: 3, point: Vec3::new(5.0, 0.0, 10.0) };
        let k = Pt { family: 0, size: 1, length: Some(2), flip: true, ..Pt::default() };
        let p = insert_params(&l, &k, std::slice::from_ref(&hole)).unwrap();
        assert_eq!(p, json!({"family": "socket_head_cap_screw", "size": "M6", "length": 20.0, "at": [5.0, 0.0, 10.0], "flip": true}));
        let p = insert_params(&l, &k, &[]).unwrap();
        assert_eq!(p["flip"], true, "{p}");
        let p = insert_params(&l, &Pt { flip: false, ..k.clone() }, std::slice::from_ref(&hole)).unwrap();
        assert!(p.get("flip").is_none(), "{p}");
    }

    /// The Flip row is in the dialog, and ticking it reaches the command OK runs.
    #[test]
    fn the_flip_row_reaches_the_command() {
        let chosen = |h: &crate::scenario::Harness| {
            let Kind::Part(k) = &h.app.dialog.as_ref().unwrap().kind else { panic!("not Insert Part") };
            commands(&h.app, k, &[]).unwrap()[0].1.clone()
        };
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        h.app.start("parts.insert");
        h.frames(3);
        assert!(chosen(&h).get("flip").is_none());
        h.step(&json!({"click":{"handle":"sketch_palette:toggle:pt_flip"}})).unwrap();
        h.frames(2);
        assert_eq!(chosen(&h)["flip"], true);
    }

    /// #10316: the Unit system list above Type picks metric or inch, and Type then lists that
    /// system's families only.
    #[test]
    fn the_system_list_picks_the_families_type_shows() {
        let chosen = |h: &crate::scenario::Harness| {
            let Kind::Part(k) = &h.app.dialog.as_ref().unwrap().kind else { panic!("not Insert Part") };
            commands(&h.app, k, &[]).unwrap()[0].1.clone()
        };
        let mut h = crate::scenario::Harness::new();
        h.app.home.open = false;
        h.app.start("parts.insert");
        h.frames(3);
        assert!(h.widget_near("Metric", "Unit system").is_some());
        assert_eq!(chosen(&h)["family"], "socket_head_cap_screw");
        h.step(&json!({"click":{"handle":"dialog:Unit system"}})).unwrap();
        h.step(&json!({"click":{"handle":"dialog:Unit system:Inch"}})).unwrap();
        h.frames(2);
        assert_eq!((chosen(&h)["family"].as_str(), chosen(&h)["size"].as_str()), (Some("hex_cap_screw_inch"), Some("1/4-20 UNC")));
        // Type now lists the inch families and no metric one.
        h.step(&json!({"click":{"handle":"dialog:Type"}})).unwrap();
        assert!(crate::scenario::handle_at("dialog:Type:Plain washer, USS (wide) (ANSI B18.22.1 Type A)").is_some());
        assert!(crate::scenario::handle_at("dialog:Type:Hex nut (ISO 4032)").is_none());
        h.step(&json!({"click":{"handle":"dialog:Type:Hex nut (inch) (ASME B18.2.2)"}})).unwrap();
        h.frames(2);
        assert_eq!(chosen(&h)["family"], "hex_nut_inch");
        // Back to metric: the first metric family again.
        h.step(&json!({"click":{"handle":"dialog:Unit system"}})).unwrap();
        h.step(&json!({"click":{"handle":"dialog:Unit system:Metric"}})).unwrap();
        h.frames(2);
        assert_eq!(chosen(&h)["family"], "socket_head_cap_screw");
    }

    /// Every dimension the library gives for a size is labelled in words, in each family.
    #[test]
    fn every_library_dimension_has_a_label_in_words() {
        crate::i18n::install();
        let mut s = solidcraft_engine::Session::default();
        let l = families(&s.execute("parts.library", &json!({})).unwrap());
        assert!(l.len() >= 7, "{}", l.len());
        for f in &l {
            for (size, row) in &f.sizes {
                for key in row.as_object().into_iter().flat_map(|o| o.keys()).filter(|k| !matches!(k.as_str(), "size" | "default_length")) {
                    let label = dimension_label(key).map(solidcraft_ui_text::tr);
                    assert!(
                        label.is_some_and(|l| l.starts_with(char::is_uppercase) && !l.contains('_') && !l.starts_with("parts.")),
                        "{} {size}: {key} is labelled {label:?}",
                        f.name
                    );
                }
            }
        }
    }
}
