//! What the material popup lists (T-572): the project's and the catalog's
//! materials in three sections, narrowed by the search box and the category
//! chip, and where the arrow keys go among them. Pure; nothing here draws.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use archviz_core::{Document, Uuid, catalog_material_rows};

use crate::browser::items::{self, Item, Key, Section};

/// Cells in one row of the grid.
pub(crate) const COLUMNS: usize = 3;
/// How many materials "Recent" holds at most (DEC-82).
const RECENT: usize = 8;
/// The category chip of materials without one.
pub(crate) const UNCATEGORIZED: &str = "Uncategorized";

/// One material of the popup.
#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub(crate) id: Uuid,
    pub(crate) item: Item,
    /// Why it cannot be picked (T-573: a variant with another footprint).
    pub(crate) refused: Option<String>,
}

/// The entries under their headings; an empty section is left out.
pub(crate) type Sections<'a> = Vec<(&'static str, Vec<&'a Entry>)>;

/// The materials of `doc`, with the catalog's unless `project_only`, by
/// name. `recent` is the last commit that named each id or hash.
pub(crate) fn entries(
    doc: &Document,
    recent: &BTreeMap<String, u64>,
    project_only: bool,
) -> Vec<Entry> {
    let mut all = doc.clone();
    if !project_only {
        for (id, row) in catalog_material_rows(doc.project.id) {
            all.materials.entry(id).or_insert(row);
        }
    }
    let mut out: Vec<Entry> = items::items(&all, &[], recent)
        .into_iter()
        .filter(|i| i.section == Section::Materials)
        .filter_map(|item| match item.key {
            Key::Material(id) => Some(Entry {
                id,
                item,
                refused: None,
            }),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| (&a.item.name, a.id).cmp(&(&b.item.name, b.id)));
    out
}

/// The category chips: each category in use, and "Uncategorized" when some
/// have one and some do not.
pub(crate) fn categories(entries: &[Entry]) -> Vec<String> {
    let mut out: Vec<String> = entries
        .iter()
        .filter_map(|e| e.item.category.clone())
        .collect();
    out.sort();
    out.dedup();
    if !out.is_empty() && entries.iter().any(|e| e.item.category.is_none()) {
        out.push(UNCATEGORIZED.to_string());
    }
    out
}

fn matches(entry: &Entry, needle: &str, category: Option<&str>) -> bool {
    let own = entry.item.category.as_deref();
    category.is_none_or(|c| c == own.unwrap_or(UNCATEGORIZED))
        && (entry.item.name.to_lowercase().contains(needle)
            || own.is_some_and(|c| c.to_lowercase().contains(needle)))
}

/// The entries the search and the chip keep: those something uses, then
/// those a commit named latest, then the rest; each once.
pub(crate) fn sections<'a>(
    entries: &'a [Entry],
    query: &str,
    category: Option<&str>,
) -> Sections<'a> {
    let needle = query.trim().to_lowercase();
    let kept = entries.iter().filter(|e| matches(e, &needle, category));
    let (used, unused): (Vec<&Entry>, Vec<&Entry>) = kept.partition(|e| e.item.used());
    let (mut recent, mut library): (Vec<&Entry>, Vec<&Entry>) =
        unused.into_iter().partition(|e| e.item.recent > 0);
    // A stable sort: ties stay by name.
    recent.sort_by_key(|e| Reverse(e.item.recent));
    if recent.len() > RECENT {
        library.extend(recent.split_off(RECENT));
        library.sort_by(|a, b| (&a.item.name, a.id).cmp(&(&b.item.name, b.id)));
    }
    [
        ("Used in this project", used),
        ("Recent", recent),
        ("Library", library),
    ]
    .into_iter()
    .filter(|(_, list)| !list.is_empty())
    .collect()
}

/// The cells in drawing order, in rows as drawn: the empty entry alone when
/// there is one, then each section in rows of [`COLUMNS`].
pub(crate) fn rows(none: bool, sections: &Sections<'_>) -> Vec<Vec<Option<Uuid>>> {
    let mut out = Vec::new();
    if none {
        out.push(vec![None]);
    }
    for (_, list) in sections {
        out.extend(
            list.chunks(COLUMNS)
                .map(|row| row.iter().map(|e| Some(e.id)).collect()),
        );
    }
    out
}

/// A press of an arrow key.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Arrow {
    Left,
    Right,
    Up,
    Down,
}

/// The cell an arrow goes to from cell `at`, counting cells in drawing
/// order. Left and right run through the rows; up and down keep the column,
/// or take the last cell of a shorter row. The ends hold.
pub(crate) fn step(rows: &[Vec<Option<Uuid>>], at: usize, arrow: Arrow) -> usize {
    let total: usize = rows.iter().map(Vec::len).sum();
    let Some(last) = total.checked_sub(1) else {
        return 0;
    };
    let at = at.min(last);
    let (mut row, mut start) = (0, 0);
    while start + rows[row].len() <= at {
        start += rows[row].len();
        row += 1;
    }
    let column = at - start;
    match arrow {
        Arrow::Left => at.saturating_sub(1),
        Arrow::Right => (at + 1).min(last),
        Arrow::Up if row > 0 => {
            let above = rows[row - 1].len();
            start - above + column.min(above - 1)
        }
        Arrow::Down if row + 1 < rows.len() => {
            start + rows[row].len() + column.min(rows[row + 1].len() - 1)
        }
        Arrow::Up | Arrow::Down => at,
    }
}
