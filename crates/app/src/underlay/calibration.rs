use super::*;

/// What a calibration makes: a new underlay or a new placement of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    New { name: String, image: ContentHash },
    Existing(Uuid),
}

/// The next click a calibration takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    First,
    Second,
    Origin,
    CheckFirst,
    CheckSecond,
    Ready,
}

/// The calibration being made (Q-83 (3)(i)): two image points and their
/// known distance, the axis direction they run, where the first lies on the
/// plan, and optionally a check distance.
#[derive(Debug, Clone, PartialEq)]
pub struct Calibration {
    pub target: Target,
    pub size: (u32, u32),
    /// Where the image is drawn until the calibration is complete.
    pub start: Placement,
    pub a: Option<PixelPoint>,
    pub b: Option<PixelPoint>,
    pub distance: String,
    /// None: the direction nearest the image's.
    pub direction: Option<Direction>,
    pub origin: Option<World>,
    pub check_a: Option<PixelPoint>,
    pub check_b: Option<PixelPoint>,
    pub check_distance: String,
}

pub(super) fn measured(value: Length) -> Sourced<Length> {
    Sourced {
        value,
        source: Source::Measured,
    }
}

impl Calibration {
    pub fn new(target: Target, size: (u32, u32), start: Placement) -> Calibration {
        Calibration {
            target,
            size,
            start,
            a: None,
            b: None,
            distance: String::new(),
            direction: None,
            origin: None,
            check_a: None,
            check_b: None,
            check_distance: String::new(),
        }
    }

    pub fn step(&self) -> Step {
        match (self.a, self.b, self.origin, self.check_a, self.check_b) {
            (None, ..) => Step::First,
            (_, None, ..) => Step::Second,
            (_, _, None, ..) => Step::Origin,
            (.., None, _) => Step::CheckFirst,
            (.., None) => Step::CheckSecond,
            _ => Step::Ready,
        }
    }

    pub fn instruction(&self) -> String {
        match self.step() {
            Step::First => "Underlay: click the first end of a known distance on the image",
            Step::Second => "Underlay: click the second end of the known distance on the image",
            Step::Origin => "Underlay: click where the first point lies on the plan",
            Step::CheckFirst => {
                "Underlay: click the first end of a check distance on the image, \
                 or Propose without one"
            }
            Step::CheckSecond => "Underlay: click the second end of the check distance",
            Step::Ready => "Underlay: type the distances in the panel at the right, then Propose",
        }
        .to_string()
    }

    /// The heading: the one chosen, else the nearest to the image's.
    pub fn heading(&self) -> Option<Direction> {
        self.direction
            .or_else(|| Some(nearest_direction(self.a?, self.b?)))
    }

    pub fn known(&self, unit: ProjectUnit) -> Option<KnownDistance> {
        Some(KnownDistance {
            pixel_a: self.a?,
            pixel_b: self.b?,
            distance: measured(parse_value(&self.distance, unit).ok()?),
        })
    }

    pub fn check(&self, unit: ProjectUnit) -> Option<KnownDistance> {
        Some(KnownDistance {
            pixel_a: self.check_a?,
            pixel_b: self.check_b?,
            distance: measured(parse_value(&self.check_distance, unit).ok()?),
        })
    }

    /// Where the image is drawn now: as calibrated once the calibration is
    /// complete, else where it started.
    pub fn placement(&self, unit: ProjectUnit) -> Placement {
        let calibrated = || {
            let (x, y) = self.origin?;
            let origin = Point {
                x: Length::from_nanometers(x),
                y: Length::from_nanometers(y),
            };
            Placement::calibrated(&self.known(unit)?, origin, self.heading()?)
        };
        calibrated().unwrap_or_else(|| self.start.clone())
    }

    /// A click at `at` (raw) or `snapped` (the plan's snap, for the origin).
    pub fn click(
        &mut self,
        unit: ProjectUnit,
        at: World,
        snapped: World,
    ) -> Result<(), &'static str> {
        let step = self.step();
        if step == Step::Origin {
            self.origin = Some(snapped);
            return Ok(());
        }
        if step == Step::Ready {
            return Err("the points are picked: Propose, or Esc to start over");
        }
        let p = self
            .placement(unit)
            .pixel_at(self.size, at)
            .ok_or("click on the image")?;
        let slot = match step {
            Step::First => &mut self.a,
            Step::Second if self.a == Some(p) => return Err("pick a second, different point"),
            Step::Second => &mut self.b,
            Step::CheckFirst => &mut self.check_a,
            Step::CheckSecond if self.check_a == Some(p) => {
                return Err("pick a second, different point");
            }
            _ => &mut self.check_b,
        };
        *slot = Some(p);
        Ok(())
    }

    /// An image point is picked (T-234).
    pub fn in_progress(&self) -> bool {
        self.a.is_some()
    }

    /// Forgets every picked point, keeping what was typed (T-234).
    pub fn restart(&mut self) {
        self.a = None;
        self.b = None;
        self.origin = None;
        self.check_a = None;
        self.check_b = None;
    }

    /// Forgets the check distance.
    pub fn clear_check(&mut self) {
        self.check_a = None;
        self.check_b = None;
        self.check_distance.clear();
    }

    /// The residual of the check as core computes it, once both distances
    /// are typed and the check's points picked.
    pub fn residual(&self, unit: ProjectUnit) -> Option<Result<Length, String>> {
        let (known, check) = (self.known(unit)?, self.check(unit)?);
        Some(residual(&known, &check).map_err(|e| e.to_string()))
    }

    /// The command this calibration proposes on `storey`.
    pub fn action(&self, storey: Uuid, unit: ProjectUnit) -> Result<Action, String> {
        let (Some(_), Some(_)) = (self.a, self.b) else {
            return Err("pick both ends of the known distance on the image".to_string());
        };
        parse_value(&self.distance, unit).map_err(|e| format!("known distance: {e}"))?;
        let calibration = self.known(unit).ok_or("type the known distance")?;
        let (x, y) = self
            .origin
            .ok_or("click where the first point lies on the plan")?;
        let origin = Point {
            x: Length::from_nanometers(x),
            y: Length::from_nanometers(y),
        };
        let heading = self.heading().ok_or("pick the known distance")?;
        let check = match (self.check_a, self.check_b) {
            (None, None) => None,
            (Some(_), Some(_)) => {
                parse_value(&self.check_distance, unit)
                    .map_err(|e| format!("check distance: {e}"))?;
                self.check(unit)
            }
            _ => return Err("pick the second end of the check distance, or clear it".to_string()),
        };
        Ok(match &self.target {
            Target::New { name, image } => Action::CreateUnderlay(CreateUnderlay {
                name: name.clone(),
                storey,
                image: image.clone(),
                calibration,
                origin,
                heading,
                check,
            }),
            Target::Existing(underlay) => Action::SetUnderlayCalibration(SetUnderlayCalibration {
                underlay: *underlay,
                calibration,
                origin,
                heading,
                check,
            }),
        })
    }
}
