use std::io::{Read, Write};
use std::net::TcpListener;

use super::*;

/// A server on 127.0.0.1 that answers one request with `reply`.
fn serve(reply: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut seen = Vec::new();
            let mut chunk = [0u8; 512];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => seen.extend_from_slice(chunk.get(..n).unwrap_or_default()),
                }
            }
            let _ = stream.write_all(&reply);
        }
    });
    format!("http://127.0.0.1:{port}/file.step")
}

fn http(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

#[test]
fn the_real_transport_reads_a_body_and_its_headers() {
    let url = serve(http("200 OK", "Content-Type: application/step\r\n", b"abc"));
    let hop = UreqTransport::build(false)
        .get(&url, 100)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(hop.status, 200);
    assert_eq!(hop.content_type, "application/step");
    assert_eq!(hop.body, b"abc");
}

#[test]
fn the_real_transport_stops_a_body_over_the_limit() {
    let url = serve(http("200 OK", "", &[b'x'; 1000]));
    let r = UreqTransport::build(false).get(&url, 100);
    assert_eq!(r.err(), Some(FetchError::TooLarge));
}

#[test]
fn the_real_transport_reports_a_redirect_and_does_not_follow_it() {
    let url = serve(http(
        "302 Found",
        "Location: https://evil.example/x\r\n",
        b"",
    ));
    let hop = UreqTransport::build(false)
        .get(&url, 100)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(hop.status, 302);
    assert_eq!(hop.location.as_deref(), Some("https://evil.example/x"));
}

#[test]
fn the_real_transport_takes_only_https_by_default() {
    let r = UreqTransport::new().get("http://127.0.0.1:9/x", 100);
    assert!(matches!(r, Err(FetchError::NotAllowed(_))));
}

#[test]
fn a_reference_resolves_against_its_page() {
    let base = "https://tormach.com/machines/1100m?tab=2";
    for (reference, want) in [
        ("/files/a.step", "https://tormach.com/files/a.step"),
        ("a.step", "https://tormach.com/machines/a.step"),
        ("//cdn.example/a.step", "https://cdn.example/a.step"),
        ("https://x.example/a", "https://x.example/a"),
        ("http://x.example/a", "http://x.example/a"),
    ] {
        assert_eq!(resolve(base, reference), want, "{reference}");
    }
    assert_eq!(
        resolve("https://tormach.com", "x.step"),
        "https://tormach.com/x.step"
    );
}

#[test]
fn a_measure_is_a_number_then_a_unit_word() {
    for yes in [
        "69 in. x 56.5 in.",
        "1,753 mm x 1,435 mm",
        "height 96\"",
        "34in wide",
        "18 inches",
    ] {
        assert!(has_measure(yes), "{yes}");
    }
    for no in ["in 2019 we", "100 percent", "index 5", "model 1100M", ""] {
        assert!(!has_measure(no), "{no}");
    }
}

#[test]
fn script_and_style_text_is_not_quoted() {
    let html =
        "<script>var w = '10 in';</script><style>a{width:5 mm}</style><p>Table 34 in. wide</p>";
    let page = read_page(html, "https://tormach.com/", "tormach.com");
    assert_eq!(page.quotes, ["Table 34 in. wide"]);
}

#[test]
fn a_page_of_junk_gives_an_empty_result() {
    for html in [
        "",
        "<",
        "<a href",
        "<a href=",
        "<a href=\"",
        "<title>",
        "<script",
    ] {
        let page = read_page(html, "https://tormach.com/", "tormach.com");
        assert!(page.candidates.is_empty(), "{html}");
    }
}
