//! The conformance fixtures (T-121) as scripts of CLI commands.
//!
//! Each fixture is written to `fixtures/<name>/commands.txt` by
//! `cargo xtask golden`: one line per `archviz` invocation, `<subcommand>
//! <request JSON>`, starting with `new`. Every later line is an `apply` of
//! one command, except where walls follow a roof (DEC-6): a wall can only
//! name a roof that exists, so the roof and its walls (and, when the roof's
//! footprint comes from the space they enclose, that space) are created in
//! one `apply` of several commands, one transaction. Ids are fixed: each
//! command's idempotency key is derived from the project id and the
//! command's number, and an entity's id from that key (8.1), so later
//! commands can name earlier entities, and a batch can name its own.
//!
//! Every length below is a G-2 value (or its plain sum, such as 216 + 64),
//! a catalog default left null, or an equipment size or position that the
//! owner left to Claude (Q-64), which is marked Proposed. The solver places
//! every wall; node positions given to `create_node` are starting guesses only.

use std::collections::BTreeMap;

use archviz_core::{
    Action, AddConstraint, Authority, Axis, Boundary, Command, ConstraintKind, CreateCeiling,
    CreateDatum, CreateElementType, CreateMaterial, CreateNode, CreateOpening, CreateRoof,
    CreateSlab, CreateSpace, CreateWall, DatumGeometry, DeclaredDimensions, Direction, Function,
    Layer, Length, OpeningEdge, OpeningKind, Overhang, PROJECT_NAMESPACE, Pitch, PlaceOccurrence,
    Placement, Point, Properties, QuarterTurns, Reference, SetStorey, Source, Sourced, Uuid,
    WallSide, WallTop, to_canonical_json,
};

const IN: i64 = 25_400_000;

fn len(inches: i64) -> Length {
    Length::from_nanometers(inches * IN)
}

fn stated(inches: i64) -> Sourced<Length> {
    Sourced {
        value: len(inches),
        source: Source::UserStated,
    }
}

fn proposed(inches: i64) -> Sourced<Length> {
    Sourced {
        value: len(inches),
        source: Source::Proposed,
    }
}

fn pt(x: i64, y: i64) -> Point {
    Point {
        x: len(x),
        y: len(y),
    }
}

/// Collects the script while handing out the ids its commands will create.
struct Script {
    project: Uuid,
    lines: Vec<String>,
    count: u32,
}

impl Script {
    /// The project id is derived from the fixture's name.
    fn new(name: &str) -> Result<Self, String> {
        let id = Uuid::derive(PROJECT_NAMESPACE, "fixture", name);
        let line = format!(
            r#"new {{"building":"Main","building_id":"{}","name":"{name}","project_id":"{id}"}}"#,
            Uuid::derive(id, "fixture", "building")
        );
        Ok(Script {
            project: id,
            lines: vec![line],
            count: 0,
        })
    }

    /// Applies one command; returns the id of its first new entity.
    fn apply(&mut self, action: Action) -> Result<Uuid, String> {
        let ids = self.apply_all(vec![action])?;
        ids.first().copied().ok_or_else(|| "no command".to_string())
    }

    /// The id of the first new entity of the command `ahead` commands from
    /// now (0: the next one).
    fn id_ahead(&self, ahead: u32) -> Uuid {
        let n = (self.count + 1 + ahead).to_string();
        Uuid::derive(
            Uuid::derive(self.project, "fixture-key", &n),
            "command",
            "0",
        )
    }

    /// Applies several commands as one transaction; returns the id of each
    /// one's first new entity.
    fn apply_all(&mut self, actions: Vec<Action>) -> Result<Vec<Uuid>, String> {
        let mut texts = Vec::new();
        let mut ids = Vec::new();
        for action in actions {
            self.count += 1;
            let n = self.count.to_string();
            let command = Command {
                id: Uuid::derive(self.project, "fixture-command", &n),
                idempotency_key: Uuid::derive(self.project, "fixture-key", &n),
                action,
            };
            texts.push(to_canonical_json(&command).map_err(|e| e.to_string())?);
            ids.push(Uuid::derive(command.idempotency_key, "command", "0"));
        }
        self.lines.push(format!(
            r#"apply {{"action":{{"commands":[{}],"kind":"commands"}},"actor":"fixture","timestamp_ms":{}}}"#,
            texts.join(","),
            self.count
        ));
        Ok(ids)
    }

    fn text(&self) -> String {
        let mut out = self.lines.join("\n");
        out.push('\n');
        out
    }

    fn storey(&mut self, ceiling: Sourced<Length>) -> Result<Uuid, String> {
        self.apply(Action::SetStorey(SetStorey {
            storey: None,
            name: "Ground".into(),
            elevation: stated(0),
            floor_to_floor: stated(120),
            default_ceiling_height: ceiling,
        }))
    }

    fn node(&mut self, x: i64, y: i64) -> Result<Uuid, String> {
        self.apply(Action::CreateNode(CreateNode {
            x: len(x),
            y: len(y),
        }))
    }

    fn datum(&mut self, name: &str, x: i64, y: i64) -> Result<Uuid, String> {
        self.apply(Action::CreateDatum(CreateDatum {
            name: name.into(),
            geometry: DatumGeometry::Point {
                x: len(x),
                y: len(y),
            },
        }))
    }

    fn material(&mut self, name: &str) -> Result<Uuid, String> {
        self.apply(Action::CreateMaterial(CreateMaterial {
            name: name.into(),
            tile_size: None,
            proxy: None,
            properties: Properties::new(),
        }))
    }

    fn distance(
        &mut self,
        a: Reference,
        b: Reference,
        axis: Axis,
        inches: i64,
    ) -> Result<Uuid, String> {
        self.apply(Action::AddConstraint(AddConstraint {
            kind: ConstraintKind::Distance {
                a,
                b,
                axis,
                value: len(inches),
                tolerance: None,
            },
            status: None,
            source: Source::UserStated,
            provenance: None,
        }))
    }

    fn space(&mut self, storey: Uuid, name: &str, seed: Point) -> Result<Uuid, String> {
        self.apply(Action::CreateSpace(CreateSpace {
            storey,
            name: name.into(),
            seed,
            finishes: None,
        }))
    }

    /// One slab over a contiguous floor: the spaces and their walls, out to
    /// the walls' far faces (DEC-5).
    fn slab(
        &mut self,
        storey: Uuid,
        spaces: Vec<Uuid>,
        thickness: Option<Sourced<Length>>,
    ) -> Result<Uuid, String> {
        self.apply(Action::CreateSlab(CreateSlab {
            storey,
            boundary: Boundary::FromSpaces { spaces },
            thickness,
            elevation: None,
        }))
    }

    fn box_type(
        &mut self,
        name: &str,
        size: (i64, i64, i64),
        authority: Authority,
    ) -> Result<Uuid, String> {
        let source = match authority {
            Authority::UserStatedExact => "G-2",
            _ => "proposed size (Q-64)",
        };
        self.apply(Action::CreateElementType(CreateElementType {
            name: name.into(),
            declared_dimensions: DeclaredDimensions {
                width: len(size.0),
                depth: len(size.1),
                height: len(size.2),
                authority,
            },
            fidelity: None,
            properties: Properties::new(),
            source: source.into(),
            license: "n/a".into(),
        }))
    }

    fn place(
        &mut self,
        storey: Uuid,
        element_type: Uuid,
        center: (i64, i64),
        turns: u8,
        source: Source,
        elevation: i64,
    ) -> Result<Uuid, String> {
        let at = |inches| Sourced {
            value: len(inches),
            source,
        };
        self.apply(Action::PlaceOccurrence(PlaceOccurrence {
            storey,
            element_type,
            placement: Placement::Floor {
                x: at(center.0),
                y: at(center.1),
                rotation: QuarterTurns::new(turns).ok_or("quarter turns")?,
                elevation: at(elevation),
            },
            clearance: None,
            fixed: false,
            overlap_allowed: false,
            light: None,
        }))
    }
}

/// A wall of one core layer.
struct WallSpec {
    storey: Uuid,
    layers: Vec<Layer>,
    left_extent: Sourced<Length>,
    top: Option<WallTop>,
}

impl WallSpec {
    fn create(
        &self,
        s: &mut Script,
        a: Uuid,
        b: Uuid,
        direction: Direction,
        function: Function,
        join_priority: u32,
    ) -> Result<Uuid, String> {
        s.apply(self.action(a, b, direction, function, join_priority))
    }

    fn action(
        &self,
        a: Uuid,
        b: Uuid,
        direction: Direction,
        function: Function,
        join_priority: u32,
    ) -> Action {
        Action::CreateWall(CreateWall {
            storey: self.storey,
            node_a: a,
            node_b: b,
            direction,
            function,
            layers: Some(self.layers.clone()),
            left_extent: Some(self.left_extent.clone()),
            base_offset: Some(stated(0)),
            top: self.top.clone(),
            join_priority: Some(join_priority),
        })
    }
}

fn node_ref(node: Uuid) -> Reference {
    Reference::Node { node }
}

fn datum_ref(datum: Uuid) -> Reference {
    Reference::Datum { datum }
}

/// A wall's exterior (right) finish face; walls run counterclockwise.
fn outside(wall: Uuid) -> Reference {
    Reference::WallFace {
        wall,
        side: WallSide::Right,
        boundary: 0,
    }
}

fn inside(wall: Uuid) -> Reference {
    Reference::WallFace {
        wall,
        side: WallSide::Left,
        boundary: 0,
    }
}

struct OpeningSpec {
    kind: OpeningKind,
    host: Uuid,
    reference: Reference,
    anchor: OpeningEdge,
    offset: i64,
    width: i64,
    height: i64,
    sill: i64,
}

fn opening(s: &mut Script, o: OpeningSpec) -> Result<Uuid, String> {
    s.apply(Action::CreateOpening(CreateOpening {
        kind: o.kind,
        host: o.host,
        reference: o.reference,
        anchor: o.anchor,
        offset: stated(o.offset),
        width: Some(stated(o.width)),
        height: Some(stated(o.height)),
        sill: Some(stated(o.sill)),
        centered: false,
    }))
}

mod l_room;
mod shop;

pub use l_room::l_room;
pub use shop::shop;

/// Every fixture: (folder name, commands.txt contents).
pub fn all() -> Result<Vec<(&'static str, String)>, String> {
    Ok(vec![("l-room", l_room()?), ("shop", shop()?)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_files_are_current() -> Result<(), String> {
        let root = crate::workspace_root();
        for (name, text) in all()? {
            let path = root.join("fixtures").join(name).join("commands.txt");
            let on_disk = std::fs::read_to_string(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .replace("\r\n", "\n");
            assert_eq!(on_disk, text, "{name}: run cargo xtask golden");
        }
        Ok(())
    }

    #[test]
    fn scripts_are_deterministic() -> Result<(), String> {
        assert_eq!(all()?, all()?);
        Ok(())
    }
}
