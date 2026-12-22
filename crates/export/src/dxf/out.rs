//! The group-code writer and the layer and handle constants.

use super::inches;

pub(super) const MODEL_SPACE: &str = "22";
/// The ACAD_PLOTSTYLENAME dictionary and its Normal placeholder.
pub(super) const PLOT_STYLE_NAMES: &str = "35";
pub(super) const PLOT_STYLE_NORMAL: &str = "36";
pub(super) const LAYERS: &[(&str, u8)] = &[
    ("0", 7),
    ("WALLS", 7),
    ("WALLS-EXISTING", 8),
    ("WALLS-DEMOLISHED", 1),
    ("OPENINGS", 4),
    ("SLABS", 9),
    ("EQUIPMENT", 3),
    ("EQUIPMENT-LABELS", 3),
    ("DIMENSIONS", 2),
    ("DATUMS", 6),
    ("DOOR-SWING", 5),
];
/// The layer of a provisional model's Proposed items, present only then.
pub(super) const PROPOSED_LAYER: (&str, u8) = ("PROPOSED", 30);
/// The distance between the baselines of two Proposed-item lines.
pub(super) const LINE_PITCH: i64 = 10 * 25_400_000;
pub(super) const TEXT_HEIGHT: i64 = 6 * 25_400_000;
pub(super) const IN: i64 = 25_400_000;

/// Group-code pairs, written with CRLF line ends.
pub(super) struct Out {
    pub(super) text: String,
    pub(super) next_handle: u32,
}

impl Out {
    pub(super) fn pair(&mut self, code: i32, value: &str) {
        self.text.push_str(&format!("{code:>3}\r\n{value}\r\n"));
    }

    pub(super) fn pairs(&mut self, items: &[(i32, &str)]) {
        for (code, value) in items {
            self.pair(*code, value);
        }
    }

    pub(super) fn handle(&mut self) -> String {
        let h = format!("{:X}", self.next_handle);
        self.next_handle += 1;
        h
    }

    pub(super) fn entity(&mut self, kind: &str, layer: &str, subclass: &str) {
        let h = self.handle();
        self.pairs(&[
            (0, kind),
            (5, &h),
            (330, MODEL_SPACE),
            (100, "AcDbEntity"),
            (8, layer),
            (100, subclass),
        ]);
    }

    pub(super) fn xy(&mut self, code: i32, p: (i64, i64)) {
        self.pair(code, &inches(p.0));
        self.pair(code + 10, &inches(p.1));
    }

    pub(super) fn polyline(&mut self, layer: &str, points: &[(i64, i64)]) {
        self.entity("LWPOLYLINE", layer, "AcDbPolyline");
        self.pairs(&[(90, &points.len().to_string()), (70, "1"), (43, "0.0")]);
        for p in points {
            self.xy(10, *p);
        }
    }

    pub(super) fn line(&mut self, layer: &str, a: (i64, i64), b: (i64, i64)) {
        self.entity("LINE", layer, "AcDbLine");
        self.xy(10, a);
        self.pair(30, "0.0");
        self.xy(11, b);
        self.pair(31, "0.0");
    }

    /// An arc counterclockwise from `start` to `end`, in whole degrees.
    pub(super) fn arc(
        &mut self,
        layer: &str,
        center: (i64, i64),
        radius: i64,
        (start, end): (u32, u32),
    ) {
        self.entity("ARC", layer, "AcDbCircle");
        self.xy(10, center);
        self.pair(30, "0.0");
        self.pair(40, &inches(radius));
        self.pair(100, "AcDbArc");
        self.pair(50, &format!("{start}.0"));
        self.pair(51, &format!("{end}.0"));
    }

    pub(super) fn point(&mut self, layer: &str, at: (i64, i64)) {
        self.entity("POINT", layer, "AcDbPoint");
        self.xy(10, at);
        self.pair(30, "0.0");
    }

    /// Text with its baseline starting at `at`.
    pub(super) fn label(&mut self, layer: &str, at: (i64, i64), value: &str) {
        self.entity("TEXT", layer, "AcDbText");
        self.xy(10, at);
        self.pair(30, "0.0");
        self.pair(40, &inches(TEXT_HEIGHT));
        self.pair(1, value);
        self.pairs(&[(50, "0.0"), (100, "AcDbText")]);
    }

    /// Text centered on `at`.
    pub(super) fn text(&mut self, layer: &str, at: (i64, i64), value: &str, rotation: &str) {
        self.entity("TEXT", layer, "AcDbText");
        self.xy(10, at);
        self.pair(30, "0.0");
        self.pair(40, &inches(TEXT_HEIGHT));
        self.pair(1, value);
        self.pairs(&[(50, rotation), (72, "1")]);
        self.xy(11, at);
        self.pairs(&[(31, "0.0"), (100, "AcDbText"), (73, "2")]);
    }
}
