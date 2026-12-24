use super::*;
// ----- reading a page

/// What a page offers, already cut down. Every string is the page's.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub title: Option<String>,
    /// STEP files on the domain, as absolute addresses.
    pub candidates: Vec<String>,
    /// Lines that print a measure, such as "69 in. x 56.5 in.".
    pub quotes: Vec<String>,
    /// Links to files that were left out: off the domain, or not STEP.
    pub dropped: usize,
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

fn squeeze(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `html` without the `<tag ...>...</tag>` blocks of `tag`.
fn cut_blocks(html: &str, tag: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let (open, close) = (format!("<{tag}"), format!("</{tag}"));
    let mut out = String::new();
    let mut at = 0;
    while let Some(start) = lower.get(at..).and_then(|s| s.find(&open)) {
        let start = at + start;
        out.push_str(html.get(at..start).unwrap_or_default());
        let after = start + open.len();
        match lower.get(after..).and_then(|s| s.find(&close)) {
            Some(end) => {
                let end = after + end;
                at = lower
                    .get(end..)
                    .and_then(|s| s.find('>'))
                    .map_or(lower.len(), |i| end + i + 1);
            }
            None => {
                at = lower.len();
            }
        }
    }
    out.push_str(html.get(at..).unwrap_or_default());
    out
}

/// The text lines of a page: tags become line breaks.
fn text_lines(html: &str) -> Vec<String> {
    let html = cut_blocks(&cut_blocks(html, "script"), "style");
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match (c, in_tag) {
            ('<', _) => {
                in_tag = true;
                text.push('\n');
            }
            ('>', true) => in_tag = false,
            (_, false) => text.push(c),
            _ => {}
        }
    }
    decode_entities(&text)
        .lines()
        .map(squeeze)
        .filter(|l| !l.is_empty())
        .collect()
}

fn title_of(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open = start + lower.get(start..)?.find('>')? + 1;
    let end = open + lower.get(open..)?.find("</title")?;
    let text = squeeze(&decode_entities(html.get(open..end)?));
    (!text.is_empty()).then(|| text.chars().take(200).collect())
}

pub(crate) fn is_text(content_type: &str) -> bool {
    let t = content_type.trim().to_ascii_lowercase();
    t.starts_with("text/html") || t.starts_with("text/plain") || t.starts_with("application/xhtml")
}

/// The `href` values of a page, entities decoded.
pub(crate) fn hrefs(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = lower.get(at..).and_then(|s| s.find("href")) {
        let start = at + i + 4;
        at = start;
        let Some(rest) = html.get(start..).map(str::trim_start) else {
            break;
        };
        let Some(rest) = rest.strip_prefix('=').map(str::trim_start) else {
            continue;
        };
        let (quote, body) = match rest.chars().next() {
            Some(q @ ('"' | '\'')) => (Some(q), rest.get(1..).unwrap_or_default()),
            _ => (None, rest),
        };
        let end = match quote {
            Some(q) => body.find(q),
            None => body.find(|c: char| c.is_whitespace() || c == '>'),
        };
        if let Some(value) = end.and_then(|e| body.get(..e)) {
            out.push(decode_entities(value.trim()));
        }
        // An unquoted value holds no other link, so it is read once; a
        // line of them would otherwise be read once for each.
        if quote.is_none() {
            at = html.len() - body.len() + end.unwrap_or(body.len());
        }
    }
    out
}

/// The extension of the last path segment, if it looks like a file's.
pub(crate) fn extension(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let after = path.get(path.find("://").map_or(0, |i| i + 3)..)?;
    let path = after.get(after.find('/')?..)?;
    let segment = path.rsplit('/').next()?;
    let ext = segment.rsplit_once('.')?.1;
    let plain = (1..=5).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric());
    plain.then(|| ext.to_ascii_lowercase())
}

pub(crate) const PAGE_EXTENSIONS: [&str; 6] = ["html", "htm", "php", "asp", "aspx", "jsp"];

pub(crate) fn is_step(ext: &str) -> bool {
    matches!(ext, "step" | "stp")
}

/// Whether `s` prints a measure: a number, then a unit as a word. Each byte
/// is looked at a few times at most, however long the line is.
pub(super) fn has_measure(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
            continue;
        }
        let mut j = i;
        while bytes
            .get(j)
            .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'.' | b','))
        {
            j += 1;
        }
        let mut k = j;
        while bytes.get(k) == Some(&b' ') {
            k += 1;
        }
        let rest = bytes.get(k..).unwrap_or_default();
        if rest.first() == Some(&b'"')
            || ["inches", "inch", "in", "mm", "cm", "ft"]
                .iter()
                .any(|unit| starts_with_word(rest, unit.as_bytes()))
        {
            return true;
        }
        i = j.max(i + 1);
    }
    false
}

/// Whether `rest` starts with `word`, in either case, and no letter follows.
fn starts_with_word(rest: &[u8], word: &[u8]) -> bool {
    rest.get(..word.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(word))
        && !rest.get(word.len()).is_some_and(u8::is_ascii_alphabetic)
}

/// Reads a fetched page for what a search returns. `page_url` is the
/// address the page was fetched from.
pub fn read_page(html: &str, page_url: &str, domain: &str) -> Page {
    let mut page = Page {
        title: title_of(html),
        ..Page::default()
    };
    for href in hrefs(html) {
        let absolute = resolve(page_url, &href);
        let Some(ext) = extension(&absolute) else {
            continue;
        };
        if PAGE_EXTENSIONS.contains(&ext.as_str()) {
            continue;
        }
        match target(&absolute, domain) {
            Ok(url) if is_step(&ext) && url.len() <= MAX_CANDIDATE_URL => {
                if !page.candidates.contains(&url) && page.candidates.len() < MAX_CANDIDATES {
                    page.candidates.push(url);
                }
            }
            _ => page.dropped += 1,
        }
    }
    for line in text_lines(html) {
        if page.quotes.len() >= MAX_QUOTES {
            break;
        }
        if has_measure(&line) {
            let quote: String = line.chars().take(MAX_QUOTE_CHARS).collect();
            if !page.quotes.contains(&quote) {
                page.quotes.push(quote);
            }
        }
    }
    page
}
