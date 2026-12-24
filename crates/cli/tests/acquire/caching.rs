//! T-653 (spec 9.6; REVIEW-5 M-4): a manufacturer's search goes through the
//! cache and the rate limit every other source uses.

use std::sync::Arc;
use std::time::Duration;

use archviz_cli::sources::Web;

use super::*;
use crate::acquire_materials::support::Time;

fn timed(name: &str) -> (PathBuf, Shared, Script, Time) {
    let (root, _, mut shared, script) = fresh(name);
    let time = Time::default();
    shared.web = Web::with_clock(Arc::new(time.clone()));
    approved(&mut shared);
    (root, shared, script, time)
}

fn search(shared: &mut Shared, url: &str) -> Result<Value, archviz_cli::CliError> {
    call(
        shared,
        "search_assets",
        json!({"domain": "tormach.com", "page_url": url}),
    )
}

#[test]
fn ten_equal_searches_send_one_request() {
    let (root, mut shared, script, time) = timed("cache-equal");
    script.page(PAGE_URL, 200, "text/html", PAGE.as_bytes());
    let first = ok(search(&mut shared, PAGE_URL));
    for _ in 0..9 {
        assert_eq!(ok(search(&mut shared, PAGE_URL)), first);
    }
    assert_eq!(script.asked(), [PAGE_URL]);
    assert_eq!(time.slept(), []);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn ten_searches_on_one_host_are_a_second_apart() {
    let (root, mut shared, script, time) = timed("cache-rate");
    for i in 0..10 {
        let url = format!("https://tormach.com/machines/{i}");
        script.page(&url, 200, "text/html", PAGE.as_bytes());
        ok(search(&mut shared, &url));
    }
    assert_eq!(script.asked().len(), 10);
    assert_eq!(time.slept(), [Duration::from_secs(1); 9]);
    let _ = std::fs::remove_dir_all(&root);
}

/// A kept answer is not a way round the user's approval, and a page that is
/// not text is not kept.
#[test]
fn only_a_readable_page_on_an_approved_domain_is_answered_from_the_cache() {
    let (root, mut shared, script, _) = timed("cache-refused");
    script.page(PAGE_URL, 200, "application/octet-stream", b"MZ");
    assert!(search(&mut shared, PAGE_URL).is_err());
    script.page(PAGE_URL, 200, "text/html", PAGE.as_bytes());
    ok(search(&mut shared, PAGE_URL));
    assert_eq!(script.asked().len(), 2);
    shared.approvals.disallow("tormach.com");
    assert_eq!(
        code(search(&mut shared, PAGE_URL)),
        Some(ErrorCode::Blocked)
    );
    let _ = std::fs::remove_dir_all(&root);
}
