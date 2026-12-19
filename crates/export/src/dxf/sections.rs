//! The fixed tables, records and layouts of the R2000 structure.

use super::out::Out;

pub(super) fn table(out: &mut Out, name: &str, handle: &str, count: usize) {
    out.pairs(&[
        (0, "TABLE"),
        (2, name),
        (5, handle),
        (330, "0"),
        (100, "AcDbSymbolTable"),
        (70, &count.to_string()),
    ]);
}

pub(super) fn record(
    out: &mut Out,
    kind: &str,
    handle: &str,
    owner: &str,
    subclass: &str,
    name: &str,
) {
    out.pairs(&[
        (0, kind),
        (5, handle),
        (330, owner),
        (100, "AcDbSymbolTableRecord"),
        (100, subclass),
        (2, name),
        (70, "0"),
    ]);
}

pub(super) fn layout(
    out: &mut Out,
    handle: &str,
    name: &str,
    flags: &str,
    tab: &str,
    block_record: &str,
) {
    out.pairs(&[
        (0, "LAYOUT"),
        (5, handle),
        (330, "32"),
        (100, "AcDbPlotSettings"),
        (1, ""),
        (2, "none_device"),
        (4, ""),
        (6, ""),
    ]);
    for code in [40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 140, 141] {
        out.pair(code, "0.0");
    }
    out.pairs(&[
        (142, "1.0"),
        (143, "1.0"),
        (70, "688"),
        (72, "0"),
        (73, "0"),
        (74, "5"),
        (7, ""),
        (75, "16"),
        (147, "1.0"),
        (148, "0.0"),
        (149, "0.0"),
        (100, "AcDbLayout"),
        (1, name),
        (70, flags),
        (71, tab),
        (10, "0.0"),
        (20, "0.0"),
        (11, "12.0"),
        (21, "9.0"),
        (12, "0.0"),
        (22, "0.0"),
        (32, "0.0"),
        (14, "0.0"),
        (24, "0.0"),
        (34, "0.0"),
        (15, "0.0"),
        (25, "0.0"),
        (35, "0.0"),
        (146, "0.0"),
        (13, "0.0"),
        (23, "0.0"),
        (33, "0.0"),
        (16, "1.0"),
        (26, "0.0"),
        (36, "0.0"),
        (17, "0.0"),
        (27, "1.0"),
        (37, "0.0"),
        (76, "0"),
        (330, block_record),
    ]);
}
