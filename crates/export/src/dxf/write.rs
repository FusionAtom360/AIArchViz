//! The whole file: header, tables, entities and objects.

use super::DxfError;
use super::inches;
use super::items::{Item, bounds, items, notes, points};
use super::out::{IN, LAYERS, Out, PLOT_STYLE_NAMES, PLOT_STYLE_NORMAL, PROPOSED_LAYER};
use super::sections::{layout, record, table};
use archviz_core::{Document, GeometryError, check_document_limit, proposed_items};

/// The DXF text of `document`, which should be derived (solved).
pub fn write_dxf(document: &Document) -> Result<String, DxfError> {
    check_document_limit(document).map_err(DxfError::Limit)?;
    let proposed = proposed_items(document).map_err(DxfError::Canonical)?;
    let mut items = items(document)?;
    let notes = notes(&items, &proposed);
    items.extend(notes);
    let (min, max) = bounds(items.iter().flat_map(points)).unwrap_or(((0, 0), (0, 0)));
    let mut layers = LAYERS.to_vec();
    if !proposed.is_empty() {
        layers.push(PROPOSED_LAYER);
    }
    // Entities take handles from 0x100 up; fixed objects use lower handles.
    let mut body = Out {
        text: String::new(),
        next_handle: 0x100,
    };
    for item in &items {
        match item {
            Item::Outline(layer, pts) => body.polyline(layer, pts),
            Item::Line(layer, a, b) => body.line(layer, *a, *b),
            Item::Arc {
                layer,
                center,
                radius,
                start,
                end,
                ..
            } => body.arc(layer, *center, *radius, (*start, *end)),
            Item::Text(layer, at, value, rotation) => body.text(layer, *at, value, rotation),
            Item::Datum(at, name) => {
                body.point("DATUMS", *at);
                body.label("DATUMS", *at, name);
            }
            Item::Note(at, line) => body.label(PROPOSED_LAYER.0, *at, line),
        }
    }
    let seed = format!("{:X}", body.next_handle);

    let mut out = Out {
        text: String::new(),
        next_handle: 0,
    };
    // HEADER
    out.pairs(&[(0, "SECTION"), (2, "HEADER")]);
    out.pairs(&[
        (9, "$ACADVER"),
        (1, "AC1015"),
        (9, "$DWGCODEPAGE"),
        (3, "ANSI_1252"),
        (9, "$HANDSEED"),
        (5, &seed),
    ]);
    out.pairs(&[
        (9, "$INSUNITS"),
        (70, "1"),
        (9, "$LUNITS"),
        (70, "4"),
        (9, "$LUPREC"),
        (70, "4"),
        (9, "$MEASUREMENT"),
        (70, "0"),
    ]);
    out.pair(9, "$EXTMIN");
    out.xy(10, min);
    out.pair(30, "0.0");
    out.pair(9, "$EXTMAX");
    out.xy(10, max);
    out.pair(30, "0.0");
    out.pair(0, "ENDSEC");
    out.pairs(&[(0, "SECTION"), (2, "CLASSES"), (0, "ENDSEC")]);
    // TABLES
    out.pairs(&[(0, "SECTION"), (2, "TABLES")]);
    table(&mut out, "VPORT", "2", 1);
    record(
        &mut out,
        "VPORT",
        "3",
        "2",
        "AcDbViewportTableRecord",
        "*Active",
    );
    let overflow = || DxfError::Geometry(GeometryError::Overflow);
    let width = max.0.checked_sub(min.0).ok_or_else(overflow)?.max(IN);
    let height = max.1.checked_sub(min.1).ok_or_else(overflow)?.max(IN);
    let view_height = height.checked_add(height / 5).ok_or_else(overflow)?;
    let centre = (min.0 / 2 + max.0 / 2, min.1 / 2 + max.1 / 2);
    out.pairs(&[(10, "0.0"), (20, "0.0"), (11, "1.0"), (21, "1.0")]);
    out.xy(12, centre);
    out.pairs(&[
        (13, "0.0"),
        (23, "0.0"),
        (14, "0.5"),
        (24, "0.5"),
        (15, "0.5"),
        (25, "0.5"),
        (16, "0.0"),
        (26, "0.0"),
        (36, "1.0"),
        (17, "0.0"),
        (27, "0.0"),
        (37, "0.0"),
    ]);
    out.pair(40, &inches(view_height));
    out.pair(41, &format!("{}", width / height.max(1) + 1));
    out.pairs(&[
        (42, "50.0"),
        (43, "0.0"),
        (44, "0.0"),
        (50, "0.0"),
        (51, "0.0"),
        (71, "0"),
        (72, "100"),
        (73, "1"),
        (74, "3"),
        (75, "0"),
        (76, "0"),
        (77, "0"),
        (78, "0"),
    ]);
    out.pair(0, "ENDTAB");
    table(&mut out, "LTYPE", "4", 3);
    for (h, name, description) in [
        ("5", "ByBlock", ""),
        ("6", "ByLayer", ""),
        ("7", "Continuous", "Solid line"),
    ] {
        record(&mut out, "LTYPE", h, "4", "AcDbLinetypeTableRecord", name);
        out.pairs(&[(3, description), (72, "65"), (73, "0"), (40, "0.0")]);
    }
    out.pair(0, "ENDTAB");
    table(&mut out, "LAYER", "8", layers.len());
    for (i, (name, colour)) in layers.iter().enumerate() {
        let h = format!("{:X}", 0x10 + i);
        record(&mut out, "LAYER", &h, "8", "AcDbLayerTableRecord", name);
        // R2000 layers must name a plot style (G-3): the Normal placeholder.
        out.pairs(&[
            (62, &colour.to_string()),
            (6, "Continuous"),
            (390, PLOT_STYLE_NORMAL),
        ]);
    }
    out.pair(0, "ENDTAB");
    table(&mut out, "STYLE", "9", 1);
    record(
        &mut out,
        "STYLE",
        "A",
        "9",
        "AcDbTextStyleTableRecord",
        "Standard",
    );
    out.pairs(&[
        (40, "0.0"),
        (41, "1.0"),
        (50, "0.0"),
        (71, "0"),
        (42, "2.5"),
        (3, "txt"),
        (4, ""),
    ]);
    out.pair(0, "ENDTAB");
    table(&mut out, "VIEW", "B", 0);
    out.pair(0, "ENDTAB");
    table(&mut out, "UCS", "C", 0);
    out.pair(0, "ENDTAB");
    table(&mut out, "APPID", "D", 1);
    record(&mut out, "APPID", "E", "D", "AcDbRegAppTableRecord", "ACAD");
    out.pair(0, "ENDTAB");
    table(&mut out, "DIMSTYLE", "F", 1);
    out.pairs(&[(100, "AcDbDimStyleTable"), (71, "1")]);
    out.pairs(&[
        (0, "DIMSTYLE"),
        (105, "20"),
        (330, "F"),
        (100, "AcDbSymbolTableRecord"),
        (100, "AcDbDimStyleTableRecord"),
        (2, "Standard"),
        (70, "0"),
    ]);
    out.pair(0, "ENDTAB");
    table(&mut out, "BLOCK_RECORD", "21", 2);
    record(
        &mut out,
        "BLOCK_RECORD",
        "22",
        "21",
        "AcDbBlockTableRecord",
        "*Model_Space",
    );
    out.pair(340, "33");
    record(
        &mut out,
        "BLOCK_RECORD",
        "23",
        "21",
        "AcDbBlockTableRecord",
        "*Paper_Space",
    );
    out.pair(340, "34");
    out.pairs(&[(0, "ENDTAB"), (0, "ENDSEC")]);
    // BLOCKS
    out.pairs(&[(0, "SECTION"), (2, "BLOCKS")]);
    for (begin, end, owner, name, paper) in [
        ("24", "25", "22", "*Model_Space", false),
        ("26", "27", "23", "*Paper_Space", true),
    ] {
        out.pairs(&[(0, "BLOCK"), (5, begin), (330, owner), (100, "AcDbEntity")]);
        if paper {
            out.pair(67, "1");
        }
        out.pairs(&[
            (8, "0"),
            (100, "AcDbBlockBegin"),
            (2, name),
            (70, "0"),
            (10, "0.0"),
            (20, "0.0"),
            (30, "0.0"),
            (3, name),
            (1, ""),
        ]);
        out.pairs(&[(0, "ENDBLK"), (5, end), (330, owner), (100, "AcDbEntity")]);
        if paper {
            out.pair(67, "1");
        }
        out.pairs(&[(8, "0"), (100, "AcDbBlockEnd")]);
    }
    out.pair(0, "ENDSEC");
    // ENTITIES
    out.pairs(&[(0, "SECTION"), (2, "ENTITIES")]);
    out.text.push_str(&body.text);
    out.pair(0, "ENDSEC");
    // OBJECTS
    out.pairs(&[(0, "SECTION"), (2, "OBJECTS")]);
    out.pairs(&[
        (0, "DICTIONARY"),
        (5, "30"),
        (330, "0"),
        (100, "AcDbDictionary"),
        (281, "1"),
        (3, "ACAD_GROUP"),
        (350, "31"),
        (3, "ACAD_LAYOUT"),
        (350, "32"),
        (3, "ACAD_PLOTSTYLENAME"),
        (350, PLOT_STYLE_NAMES),
    ]);
    out.pairs(&[
        (0, "DICTIONARY"),
        (5, "31"),
        (330, "30"),
        (100, "AcDbDictionary"),
        (281, "1"),
    ]);
    out.pairs(&[
        (0, "DICTIONARY"),
        (5, "32"),
        (330, "30"),
        (100, "AcDbDictionary"),
        (281, "1"),
        (3, "Layout1"),
        (350, "34"),
        (3, "Model"),
        (350, "33"),
    ]);
    layout(&mut out, "33", "Model", "1", "0", "22");
    layout(&mut out, "34", "Layout1", "0", "1", "23");
    // The plot style names dictionary, whose default is the Normal placeholder.
    out.pairs(&[
        (0, "ACDBDICTIONARYWDFLT"),
        (5, PLOT_STYLE_NAMES),
        (102, "{ACAD_REACTORS"),
        (330, "30"),
        (102, "}"),
        (330, "30"),
        (100, "AcDbDictionary"),
        (281, "1"),
        (3, "Normal"),
        (350, PLOT_STYLE_NORMAL),
        (100, "AcDbDictionaryWithDefault"),
        (340, PLOT_STYLE_NORMAL),
    ]);
    out.pairs(&[
        (0, "ACDBPLACEHOLDER"),
        (5, PLOT_STYLE_NORMAL),
        (102, "{ACAD_REACTORS"),
        (330, PLOT_STYLE_NAMES),
        (102, "}"),
        (330, PLOT_STYLE_NAMES),
    ]);
    out.pairs(&[(0, "ENDSEC"), (0, "EOF")]);
    Ok(out.text)
}
