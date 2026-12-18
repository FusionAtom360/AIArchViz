use super::*;

/// An opening being placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub kind: OpeningKind,
    pub site: Site,
    pub host_label: String,
    pub reference: Picked,
    /// The reference's coordinate on the host's axis.
    pub reference_at: i64,
    pub anchor: OpeningEdge,
    /// The anchor was chosen by the user, not the nearer edge.
    pub anchor_chosen: bool,
    pub offset: String,
    pub width: String,
    pub height: String,
    pub sill: String,
    /// The reference was picked by the user, not the default.
    pub(super) reference_chosen: bool,
    /// The other side, once clicked (T-252).
    pub(super) second: Option<Second>,
    /// The offset as last written from the clicks: the box still holds it
    /// unless the user retyped it.
    pub(super) offset_set: String,
    /// The project's default unit, for reading the width box.
    pub unit: ProjectUnit,
}

/// The second side of an opening placed by two clicks (T-252).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Second {
    /// The snapped coordinate on the host's axis.
    pub(super) at: i64,
    /// The width the click filled in.
    pub(super) width: String,
}

impl Draft {
    /// A draft for a click on a wall; None if the document cannot give it a
    /// reference.
    pub fn new(kind: OpeningKind, doc: &Document, scene: &Scene, site: Site) -> Option<Draft> {
        let reference = default_reference(doc, scene, &site)?;
        let reference_at = coordinate(doc, &reference.reference, site.along)?;
        let host_label = doc.walls.get(&site.host)?.label.to_string();
        let mut draft = Draft {
            kind,
            site,
            host_label,
            reference,
            reference_at,
            anchor: nearer_edge(&site, reference_at),
            anchor_chosen: false,
            offset: String::new(),
            width: String::new(),
            height: String::new(),
            sill: String::new(),
            reference_chosen: false,
            second: None,
            offset_set: String::new(),
            unit: doc.project.default_unit,
        };
        draft.refresh();
        Some(draft)
    }

    /// Fills the offset from the sides, the reference and the anchor. With
    /// one side, the anchor edge is there; with two, the first side stays an
    /// edge of the opening and the second tells which way it runs. A width
    /// that does not parse leaves the offset as it was.
    fn refresh(&mut self) {
        let Some(second) = &self.second else {
            if !self.anchor_chosen {
                self.anchor = nearer_edge(&self.site, self.reference_at);
            }
            self.offset =
                offset(&self.site, self.reference_at).map_or_else(String::new, format_length);
            self.offset_set.clone_from(&self.offset);
            return;
        };
        let width = if self.width.trim().is_empty() {
            Some(opening_size(self.kind).width)
        } else {
            parse_value(&self.width, self.unit).ok()
        };
        let Some(width) = width.map(|w| i128::from(w.nanometers())) else {
            return;
        };
        // Offsets from the reference, positive toward node_b.
        let from =
            |at: i64| i128::from(self.site.dir) * (i128::from(at) - i128::from(self.reference_at));
        let (first, other) = (from(self.site.at), from(second.at));
        let start = if first < other { first } else { first - width };
        if !self.anchor_chosen {
            self.anchor = if start.abs() <= (start + width).abs() {
                OpeningEdge::Start
            } else {
                OpeningEdge::End
            };
        }
        let edge = start
            + match self.anchor {
                OpeningEdge::Start => 0,
                OpeningEdge::Center => width / 2,
                OpeningEdge::End => width,
            };
        self.offset = i64::try_from(edge).map_or_else(
            |_| String::new(),
            |v| format_length(Length::from_nanometers(v)),
        );
        self.offset_set.clone_from(&self.offset);
    }

    /// The second side's coordinate on the host's axis, once clicked.
    pub fn second(&self) -> Option<i64> {
        self.second.as_ref().map(|s| s.at)
    }

    /// Takes the other side of the opening, at `at` along the host: the
    /// distance between the sides is the width. Unless the user picked one,
    /// the reference is the default of whichever side is nearer an end of
    /// the host, so the order of the clicks does not matter.
    pub fn set_second(&mut self, doc: &Document, scene: &Scene, at: i64) {
        if !self.reference_chosen
            && let Some((a, b)) = ends(doc, &self.site)
        {
            let key = |v: i64| {
                let v = i128::from(v);
                (
                    (v - i128::from(a)).abs().min((v - i128::from(b)).abs()),
                    i128::from(self.site.dir) * v,
                )
            };
            let side = Site {
                at: if key(at) < key(self.site.at) {
                    at
                } else {
                    self.site.at
                },
                ..self.site
            };
            if let Some(reference) = default_reference(doc, scene, &side)
                && let Some(c) = coordinate(doc, &reference.reference, self.site.along)
            {
                self.reference = reference;
                self.reference_at = c;
            }
        }
        let between = (i128::from(at) - i128::from(self.site.at)).abs();
        self.width = i64::try_from(between).map_or_else(
            |_| String::new(),
            |v| format_length(Length::from_nanometers(v)),
        );
        self.second = Some(Second {
            at,
            width: self.width.clone(),
        });
        self.refresh();
    }

    /// After the width box or the kind changed: with two sides the offset
    /// moves so the first side stays, unless the user retyped the offset.
    pub fn follow(&mut self) {
        if self.second.is_some() && self.offset == self.offset_set {
            self.refresh();
        }
    }

    /// Drops the second side, keeping the first.
    pub fn drop_second(&mut self, doc: &Document, scene: &Scene) {
        let chosen = self.reference_chosen.then(|| self.reference.clone());
        self.move_to(doc, scene, self.site);
        if let Some(reference) = chosen {
            // It was accepted for this wall before.
            let _ = self.set_reference(doc, reference);
        }
    }

    /// Starts again at a click on the same or another wall.
    pub fn move_to(&mut self, doc: &Document, scene: &Scene, site: Site) {
        if let Some(fresh) = Draft::new(self.kind, doc, scene, site) {
            // A width the second click filled goes with it.
            if self.second.as_ref().is_some_and(|s| s.width == self.width) {
                self.width.clear();
            }
            let (width, height, sill) = (
                std::mem::take(&mut self.width),
                std::mem::take(&mut self.height),
                std::mem::take(&mut self.sill),
            );
            let chosen = self.anchor_chosen.then_some(self.anchor);
            *self = Draft {
                width,
                height,
                sill,
                ..fresh
            };
            if let Some(anchor) = chosen {
                self.set_anchor(anchor);
            }
        }
    }

    /// Re-picks the reference; refused if it has no coordinate on the
    /// host's axis.
    pub fn set_reference(&mut self, doc: &Document, picked: Picked) -> Result<(), &'static str> {
        if picked.axis.is_some_and(|a| a != self.site.along) {
            return Err(
                "that reference does not lie along the wall: pick a face, edge or datum \
                        across it",
            );
        }
        let at = coordinate(doc, &picked.reference, self.site.along)
            .ok_or("that reference has no position along the wall")?;
        self.reference = picked;
        self.reference_at = at;
        self.reference_chosen = true;
        self.refresh();
        Ok(())
    }

    /// Chooses which edge of the opening the offset runs to; the opening
    /// stays where it was clicked, so the offset follows.
    pub fn set_anchor(&mut self, anchor: OpeningEdge) {
        self.anchor = anchor;
        self.anchor_chosen = true;
        self.refresh();
    }

    /// CreateOpening for the draft: the typed offset, and each typed size
    /// as user-stated (blank ones are left to the catalog defaults). A door
    /// sends no sill, whatever the draft still holds (T-248).
    pub fn action(&self, unit: ProjectUnit) -> Result<Action, String> {
        let offset = parse_signed(&self.offset, unit).map_err(|e| format!("offset: {e}"))?;
        let size = |name: &str, text: &str| -> Result<Option<Sourced<Length>>, String> {
            if text.trim().is_empty() {
                return Ok(None);
            }
            parse_value(text, unit)
                .map(|value| {
                    Some(Sourced {
                        value,
                        source: Source::UserStated,
                    })
                })
                .map_err(|e| format!("{name}: {e}"))
        };
        Ok(Action::CreateOpening(CreateOpening {
            kind: self.kind,
            host: self.site.host,
            reference: self.reference.reference,
            anchor: self.anchor,
            offset: Sourced {
                value: offset,
                source: Source::UserStated,
            },
            width: size("width", &self.width)?,
            height: size("height", &self.height)?,
            sill: if has_sill(self.kind) {
                size("sill", &self.sill)?
            } else {
                None
            },
            centered: false,
        }))
    }
}
