use super::*;

fn tokens(src: &str) -> Vec<(usize, usize, &'static str)> {
    scan_source(src)
}

#[test]
fn flags_the_done_when_line() {
    assert_eq!(
        tokens("let x: f64 = 0.0;"),
        vec![(1, 8, "f64"), (1, 14, FLOAT_LITERAL)]
    );
}

#[test]
fn flags_f32_and_suffixed_literals() {
    assert_eq!(
        tokens("fn a(v: f32) {}\nconst B: u8 = 1.0f64 as u8;"),
        vec![(1, 9, "f32"), (2, 15, FLOAT_LITERAL), (2, 18, "f64")]
    );
}

#[test]
fn flags_paths_and_generics() {
    assert_eq!(
        tokens("let v: Vec<f64> = std::f32::consts::PI;"),
        vec![(1, 12, "f64"), (1, 24, "f32")]
    );
}

#[test]
fn ignores_line_and_doc_comments() {
    let src = "// f64 here\n/// doc f32\n//! inner f64\nlet a = 1; // trailing f64\n";
    assert!(tokens(src).is_empty());
}

#[test]
fn ignores_nested_block_comments() {
    let src = "/* outer /* inner f64 */ still comment f32 */ let y: f64 = 0.0;";
    assert_eq!(tokens(src), vec![(1, 54, "f64"), (1, 60, FLOAT_LITERAL)]);
}

#[test]
fn multi_line_block_comment_keeps_line_numbers() {
    let src = "/*\n f64\n*/\nlet z: f32;";
    assert_eq!(tokens(src), vec![(4, 8, "f32")]);
}

#[test]
fn comment_markers_inside_strings_are_not_comments() {
    let src = "let s = \"http://x\"; let t: f64 = 0.0;";
    assert_eq!(tokens(src), vec![(1, 28, "f64"), (1, 34, FLOAT_LITERAL)]);
}

#[test]
fn escaped_quote_does_not_end_string() {
    let src = "let s = \"a\\\"//\"; f64";
    assert_eq!(tokens(src), vec![(1, 18, "f64")]);
}

#[test]
fn raw_strings_are_skipped_for_comment_detection() {
    let src = "let s = r#\"a \"// b\"#; f32";
    assert_eq!(tokens(src), vec![(1, 23, "f32")]);
}

#[test]
fn string_contents_still_count() {
    assert_eq!(tokens("let s = \"f64\";"), vec![(1, 10, "f64")]);
}

#[test]
fn char_literals_and_lifetimes() {
    let src = "fn f<'a>(x: &'a str) -> char { let _ = '\"'; let _ = '/'; '\\'' } // f64";
    assert!(tokens(src).is_empty());
}

#[test]
fn identifiers_containing_the_text_are_flagged() {
    assert_eq!(
        tokens("v.as_f64(); n.to_f64(); f64_from(1); let af32 = 2; let f640 = 3;"),
        vec![
            (1, 6, "f64"),
            (1, 18, "f64"),
            (1, 25, "f64"),
            (1, 43, "f32"),
            (1, 56, "f64"),
        ]
    );
}

#[test]
fn hex_integers_containing_the_text_pass() {
    assert!(tokens("let a = 0xf64; let b = 0xF32_u32; let c = 0x1e3;").is_empty());
}

#[test]
fn flags_decimal_and_exponent_literals() {
    assert_eq!(
        tokens("let a = 0.5; let b = 1e3; let c = 2.; let d = 1_000.25E-3;"),
        vec![
            (1, 9, FLOAT_LITERAL),
            (1, 22, FLOAT_LITERAL),
            (1, 35, FLOAT_LITERAL),
            (1, 47, FLOAT_LITERAL),
        ]
    );
}

#[test]
fn flags_float_literals_at_line_end_and_in_ranges() {
    assert_eq!(
        tokens("let a = 2.\nfor x in 1.5..2.5 {}"),
        vec![
            (1, 9, FLOAT_LITERAL),
            (2, 10, FLOAT_LITERAL),
            (2, 15, FLOAT_LITERAL),
        ]
    );
}

#[test]
fn ranges_tuple_fields_and_integers_pass() {
    let src = "for i in 0..5 {} let _ = 0..=9; let a = x.0; let b = t.0.1; \
                   let c = 7u8; let d = 1_000i64; let e = 0b1010_u8; let f = 0o17; \
                   let g = 2.max(3); let h = 1.pow(2); let k = 3._x;";
    assert!(tokens(src).is_empty(), "{:?}", tokens(src));
}

#[test]
fn new_forms_in_comments_and_strings_pass() {
    let src = "// 0.5 as_f64 1e3\n/* 2. to_f64 */ let s = \"0.5 as_f64 1e3 2.\"; \
                   let r = r#\"f64_from 1.25\"#; let c = '5';";
    assert!(tokens(src).is_empty(), "{:?}", tokens(src));
}

#[test]
fn identifiers_with_digits_are_not_literals() {
    assert!(tokens("let x1 = a2.b3; let v = e1;").is_empty());
}

#[test]
fn scan_dir_walks_recursively_and_skips_non_rust_files() -> io::Result<()> {
    let root = std::env::temp_dir().join(format!("xtask-float-lint-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src/nested"))?;
    fs::write(root.join("src/lib.rs"), "// f64\npub fn ok() {}\n")?;
    fs::write(root.join("src/nested/bad.rs"), "\nlet x: f64 = 0;\n")?;
    fs::write(root.join("notes.md"), "f64 in markdown is fine\n")?;
    let findings = scan_dir(&root);
    fs::remove_dir_all(&root)?;
    let findings = findings?;
    assert_eq!(findings.len(), 1);
    assert!(findings[0].path.ends_with("src/nested/bad.rs"));
    assert_eq!((findings[0].line, findings[0].column), (2, 8));
    Ok(())
}

#[test]
fn core_crate_is_clean() -> io::Result<()> {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/core");
    let findings = scan_dir(&core)?;
    assert!(findings.is_empty(), "{findings:?}");
    Ok(())
}
