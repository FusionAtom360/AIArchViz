//! A server that tries to overflow a result (T-384, T-654): a page of long
//! links and long lines of four-byte characters, and a file that is a model.

use archviz_cli::acquire::{FetchError, Hop, Transport};

use super::materials;

pub struct Hostile;

impl Transport for Hostile {
    fn get(&mut self, url: &str, _max: usize) -> Result<Hop, FetchError> {
        if let Some(hop) = materials::reply(url) {
            return Ok(hop);
        }
        let (content_type, body) = if url.ends_with(".step") {
            (
                "application/step",
                "ISO-10303-21;\nEND-ISO-10303-21;\n".to_string(),
            )
        } else {
            let mut html = format!("<title>{}</title>", "𝕥".repeat(5000));
            for n in 0..300 {
                html.push_str(&format!(
                    "<a href=\"/{}{n}.step\">x</a><p>{n} {} 12 in. {}</p>",
                    "p".repeat(250),
                    "𝕨".repeat(400),
                    "𝕫".repeat(400)
                ));
            }
            ("text/html", html)
        };
        Ok(Hop {
            status: 200,
            location: None,
            content_type: content_type.to_string(),
            body: body.into_bytes(),
        })
    }

    fn fork(&self) -> Box<dyn Transport> {
        Box::new(Hostile)
    }
}
