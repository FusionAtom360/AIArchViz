//! The Project tab's Site section (T-603, docs/mockups/31): an add button
//! while there is no site; then typed fields, each proposed with SetSite
//! through the review bar when Enter is pressed in it. Only the date is
//! filled in before the user types.

mod pick;

use crate::App;
use crate::plan_view::WARNING;
use archviz_core::{
    Action, DEFAULT_DATE, DaylightSaving, Microdegrees, MonthDay, SetSite, Site, Source, Sourced,
    UtcOffset, check_date, check_latitude, check_longitude, check_north, check_offset,
};
use eframe::egui;
use pick::{date_row, saving_list};

/// The width of the column of labels.
const LABEL: f32 = 100.0;
/// The boxes of the form, in order.
const FIELDS: [Field; 4] = [
    Field::Latitude,
    Field::Longitude,
    Field::Offset,
    Field::North,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Latitude,
    Longitude,
    Offset,
    North,
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Field::Latitude => "Latitude",
            Field::Longitude => "Longitude",
            Field::Offset => "UTC offset",
            Field::North => "North bearing",
        }
    }

    /// The id its box is drawn under.
    pub(crate) fn id(self) -> egui::Id {
        egui::Id::unique(("site", self.label()))
    }
}

/// What is typed and not proposed yet.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Form {
    /// The form for a new site is open.
    adding: bool,
    /// The project's version the drafts of an existing site were typed on.
    version: u64,
    text: [Option<String>; 4],
    day: Option<String>,
    month: Option<u8>,
    saving: Option<DaylightSaving>,
}

fn stated<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::UserStated,
    }
}

fn read_degrees(
    field: Field,
    text: &str,
    check: fn(Microdegrees) -> Result<(), &'static str>,
) -> Result<Microdegrees, &'static str> {
    let unread = match field {
        Field::Latitude => "Latitude must be from -90 to 90, with at most 6 decimals.",
        Field::Longitude => "Longitude must be from -180 to 180, with at most 6 decimals.",
        _ => "North bearing must be at least 0 and less than 360.",
    };
    let value = Microdegrees::parse(text).ok_or(unread)?;
    check(value)?;
    Ok(value)
}

fn read_offset(text: &str) -> Result<UtcOffset, &'static str> {
    let value = UtcOffset::parse(text).ok_or("UTC offset is written as -6:00.")?;
    check_offset(value)?;
    Ok(value)
}

fn read_date(month: u8, day: &str) -> Result<MonthDay, &'static str> {
    let date = MonthDay {
        month,
        day: day.trim().parse().unwrap_or(0),
    };
    check_date(date)?;
    Ok(date)
}

/// Why the text of one box cannot be; None for a good one.
fn wrong(field: Field, text: &str) -> Option<&'static str> {
    match field {
        Field::Latitude => read_degrees(field, text, check_latitude).err(),
        Field::Longitude => read_degrees(field, text, check_longitude).err(),
        Field::North => read_degrees(field, text, check_north).err(),
        Field::Offset => read_offset(text).err(),
    }
}

/// The text of a box of an existing site.
fn shown(site: &Site, field: Field) -> String {
    match field {
        Field::Latitude => site.latitude.value.coordinate_text(),
        Field::Longitude => site.longitude.value.coordinate_text(),
        Field::Offset => site.utc_offset.value.text(),
        Field::North => site.north_bearing.value.text(),
    }
}

fn proposed(site: &Site, field: Field) -> bool {
    let source = match field {
        Field::Latitude => site.latitude.source,
        Field::Longitude => site.longitude.source,
        Field::Offset => site.utc_offset.source,
        Field::North => site.north_bearing.source,
    };
    source == Source::Proposed
}

fn current(site: &Site) -> SetSite {
    SetSite {
        latitude: site.latitude.clone(),
        longitude: site.longitude.clone(),
        utc_offset: site.utc_offset.clone(),
        daylight_saving: site.daylight_saving.clone(),
        north_bearing: site.north_bearing.clone(),
        default_date: Some(site.default_date.clone()),
    }
}

/// `site` with what was typed in `field`, stated by the user; None while it
/// cannot be.
fn with_field(site: &Site, field: Field, text: &str) -> Option<SetSite> {
    let mut out = current(site);
    match field {
        Field::Latitude => {
            out.latitude = stated(read_degrees(field, text, check_latitude).ok()?);
        }
        Field::Longitude => {
            out.longitude = stated(read_degrees(field, text, check_longitude).ok()?);
        }
        Field::North => {
            out.north_bearing = stated(read_degrees(field, text, check_north).ok()?);
        }
        Field::Offset => out.utc_offset = stated(read_offset(text).ok()?),
    }
    Some(out)
}

impl Form {
    /// The new site the form holds: None while a field is empty, an error
    /// while one is wrong.
    fn new_site(&self) -> Result<Option<SetSite>, &'static str> {
        let text = |field: Field| {
            self.text[field as usize]
                .as_deref()
                .filter(|t| !t.trim().is_empty())
        };
        for field in FIELDS {
            if let Some(why) = text(field).and_then(|t| wrong(field, t)) {
                return Err(why);
            }
        }
        let default_date = match (&self.day, self.month) {
            (None, None) => None,
            (day, month) => {
                let day = day.clone().unwrap_or_else(|| DEFAULT_DATE.day.to_string());
                Some(stated(read_date(
                    month.unwrap_or(DEFAULT_DATE.month),
                    &day,
                )?))
            }
        };
        let (Some(latitude), Some(longitude), Some(offset), Some(north), Some(saving)) = (
            text(Field::Latitude),
            text(Field::Longitude),
            text(Field::Offset),
            text(Field::North),
            self.saving,
        ) else {
            return Ok(None);
        };
        Ok(Some(SetSite {
            latitude: stated(read_degrees(Field::Latitude, latitude, check_latitude)?),
            longitude: stated(read_degrees(Field::Longitude, longitude, check_longitude)?),
            utc_offset: stated(read_offset(offset)?),
            daylight_saving: stated(saving),
            north_bearing: stated(read_degrees(Field::North, north, check_north)?),
            default_date,
        }))
    }
}

fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).weak().small());
}

/// A box of the form, outlined in amber while what it holds is wrong.
fn field_box(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &mut String,
    width: f32,
    amber: bool,
    bad: bool,
) -> egui::Response {
    ui.scope(|ui| {
        if bad {
            let stroke = egui::Stroke::new(1.0, WARNING);
            let visuals = ui.visuals_mut();
            visuals.widgets.inactive.bg_stroke = stroke;
            visuals.widgets.hovered.bg_stroke = stroke;
            visuals.selection.stroke = stroke;
        }
        let mut edit = egui::TextEdit::singleline(text).id(id);
        if amber {
            edit = edit.text_color(WARNING);
        }
        crate::widgets::sized(ui, width, edit)
    })
    .inner
}

fn entered(ui: &egui::Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

impl App {
    /// The Site section, after Storey settings.
    pub(crate) fn site_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let version = session.version();
        let site = session.document().site.clone();
        let form = &mut self.settings_panel.site;
        // A site just added closes the form; a change to the project drops
        // what was typed on the old values.
        if site.is_some() && (form.adding || form.version != version) {
            *form = Form {
                version,
                ..Form::default()
            };
        }
        let mut change = None;
        ui.separator();
        egui::CollapsingHeader::new("Site")
            .default_open(false)
            .show(ui, |ui| match (&site, form.adding) {
                (Some(site), _) => change = existing(ui, form, site),
                (None, true) => change = new(ui, form),
                (None, false) => {
                    ui.label("This project has no site.");
                    ui.weak("Sun by date and time needs a site.");
                    if ui.button("Add site…").clicked() {
                        form.adding = true;
                    }
                }
            });
        let Some((args, field)) = change else {
            return;
        };
        let what = if site.is_some() {
            "Edit site"
        } else {
            "Add site"
        };
        if self.refused_by_pending(what) {
            return;
        }
        let form = &mut self.settings_panel.site;
        match field {
            Some(Changed::Field(f)) => form.text[f as usize] = None,
            Some(Changed::Date) => (form.day, form.month) = (None, None),
            Some(Changed::Saving) => form.saving = None,
            // The new site's form stays until the site is there.
            None => {}
        }
        self.propose_actions(what, vec![Action::SetSite(args)]);
    }
}

/// What of an existing site a proposal took.
enum Changed {
    Field(Field),
    Date,
    Saving,
}

type Proposal = Option<(SetSite, Option<Changed>)>;

/// One labeled row of the form.
fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(label);
    ui.vertical(add);
    ui.end_row();
}

fn grid(id: &str) -> egui::Grid {
    egui::Grid::new(id).num_columns(2).min_col_width(LABEL)
}

fn below(field: Field) -> Option<&'static str> {
    match field {
        Field::Latitude => Some("degrees, south is negative"),
        Field::Longitude => Some("degrees, west is negative"),
        Field::Offset => Some("standard time, as -6:00"),
        Field::North => None,
    }
}

/// The four typed rows. `shows` gives the text of a box with no draft and
/// whether it is Proposed; returns the box Enter was pressed in.
fn typed_rows(
    ui: &mut egui::Ui,
    form: &mut Form,
    saving: impl FnOnce(&mut egui::Ui, &mut Form),
    shows: impl Fn(Field) -> (String, bool),
) -> Option<Field> {
    let mut pressed = None;
    let mut saving = Some(saving);
    grid("site-fields").show(ui, |ui| {
        for field in FIELDS {
            if field == Field::North
                && let Some(saving) = saving.take()
            {
                row(ui, "Daylight saving", |ui| saving(ui, form));
            }
            row(ui, field.label(), |ui| {
                let (held, amber) = shows(field);
                let draft = &mut form.text[field as usize];
                let mut text = draft.clone().unwrap_or(held);
                let bad =
                    draft.is_some() && !text.trim().is_empty() && wrong(field, &text).is_some();
                let response = field_box(
                    ui,
                    field.id(),
                    &mut text,
                    crate::widgets::FIELD,
                    amber && draft.is_none(),
                    bad,
                );
                if response.changed() {
                    *draft = Some(text);
                }
                if entered(ui, &response) && draft.is_some() {
                    pressed = Some(field);
                }
                if let Some(text) = below(field) {
                    caption(ui, text);
                }
            });
        }
    });
    caption(ui, "Degrees clockwise from true north");
    caption(ui, "to the top of the plan");
    pressed
}

/// The fields of the site there is.
fn existing(ui: &mut egui::Ui, form: &mut Form, site: &Site) -> Proposal {
    let mut picked_saving = None;
    let pressed = typed_rows(
        ui,
        form,
        |ui, _| picked_saving = saving_list(ui, Some(site.daylight_saving.value)),
        |field| (shown(site, field), proposed(site, field)),
    );
    let held = site.default_date.value;
    let (month, enter) = date_row(ui, form, held, site.default_date.source == Source::Proposed);
    if let Some(month) = month {
        form.month = Some(month);
    }
    let day = form.day.clone().unwrap_or_else(|| held.day.to_string());
    let date = read_date(form.month.unwrap_or(held.month), &day);
    let error = FIELDS
        .into_iter()
        .find_map(|f| wrong(f, form.text[f as usize].as_deref()?))
        .or(date.err());
    if let Some(why) = error {
        ui.colored_label(WARNING, why);
    }
    ui.add_space(4.0);
    caption(ui, "Press Enter in a field to propose it.");

    let now = current(site);
    if let Some(field) = pressed {
        let next = with_field(site, field, form.text[field as usize].as_deref()?)?;
        if next == now {
            form.text[field as usize] = None;
            return None;
        }
        return Some((next, Some(Changed::Field(field))));
    }
    if let Some(rule) = picked_saving.filter(|r| *r != site.daylight_saving.value) {
        let mut next = now.clone();
        next.daylight_saving = stated(rule);
        return Some((next, Some(Changed::Saving)));
    }
    if enter || month.is_some() {
        let mut next = now.clone();
        next.default_date = Some(stated(date.ok()?));
        if next == now {
            (form.day, form.month) = (None, None);
            return None;
        }
        return Some((next, Some(Changed::Date)));
    }
    None
}

/// The form for a project with no site, with Add site and Cancel.
fn new(ui: &mut egui::Ui, form: &mut Form) -> Proposal {
    typed_rows(
        ui,
        form,
        |ui, form| {
            if let Some(rule) = saving_list(ui, form.saving) {
                form.saving = Some(rule);
            }
        },
        |_| (String::new(), false),
    );
    let (month, _) = date_row(ui, form, DEFAULT_DATE, true);
    if month.is_some() {
        form.month = month;
    }
    let built = form.new_site();
    if let Err(why) = &built {
        ui.colored_label(WARNING, *why);
    }
    let ready = matches!(built, Ok(Some(_)));
    let (mut add, mut cancel) = (false, false);
    ui.horizontal(|ui| {
        add = ui
            .add_enabled(ready, egui::Button::new("Add site"))
            .clicked();
        cancel = ui.button("Cancel").clicked();
    });
    if cancel {
        *form = Form::default();
    }
    match (add, built) {
        (true, Ok(Some(args))) => Some((args, None)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
