//! Poly Haven (T-514, T-574): CC0 materials and models through its public
//! API (no key; its terms ask for a User-Agent naming the software and a
//! visible credit). A search is one request for the whole catalog of a kind,
//! kept a day, and filtered here.

use std::path::Path;

use archviz_core::{Length, TileSize};
use serde_json::Value;

use super::{
    Downloaded, Found, Hit, MAX_CATALOG_BYTES, MAX_DESCRIPTION_CHARS, MAX_NAME_CHARS,
    MaterialDownload, Media, ModelDownload, Net, Published, Role, SourceAdapter, SourceError,
    SourceKind, clean, is_image, length_of, matches, proposed_tile, published_tile, write,
};
use crate::acquire::{CREDIT, LIBRARY_API, LIBRARY_DOWNLOADS, MAX_DOWNLOAD_BYTES};

/// Where its pictures are served from.
pub const PICTURES: &str = "cdn.polyhaven.com";
/// Its website, never treated as a paid site.
pub(crate) const SITE: &str = "polyhaven.com";
const LICENSE: &str = "CC0 1.0";
const MAX_FILES_BYTES: usize = 2 * 1024 * 1024;
/// The sizes tried, largest first: 4k is the 10.3 pixel budget.
const RESOLUTIONS: [&str; 3] = ["4k", "2k", "1k"];
/// A model's textures are taken smaller: the model has a budget of its own.
const MODEL_RESOLUTIONS: [&str; 2] = ["2k", "1k"];
/// The most files one model may name.
const MAX_MODEL_FILES: usize = 32;
const MILLIMETER: i64 = 1_000_000;
/// The library's map keys and the file name each is kept under, which the
/// folder import reads. The base color comes first and is required.
const MAPS: [(&str, &str); 5] = [
    ("Diffuse", "map_diff"),
    ("nor_gl", "map_nor_gl"),
    ("Rough", "map_rough"),
    ("AO", "map_ao"),
    ("Metal", "map_metal"),
];

pub struct PolyHaven;

fn valid_slug(s: &str) -> bool {
    (1..=80).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn tile(info: &Value) -> Option<TileSize> {
    let d = info.get("dimensions")?.as_array()?;
    Some(published_tile(
        length_of(d.first()?, MILLIMETER)?,
        length_of(d.get(1)?, MILLIMETER)?,
    ))
}

/// Width, depth and height, in that order, as the library states them.
fn solid(info: &Value) -> Option<[Length; 3]> {
    let d = info.get("dimensions")?.as_array()?;
    Some([
        length_of(d.first()?, MILLIMETER)?,
        length_of(d.get(1)?, MILLIMETER)?,
        length_of(d.get(2)?, MILLIMETER)?,
    ])
}

fn proposed(info: &Value) -> TileSize {
    let side = |i: usize| {
        info.get("max_resolution")
            .and_then(|r| r.get(i))
            .and_then(Value::as_i64)
    };
    let (w, h) = side(0).zip(side(1)).unwrap_or((1, 1));
    proposed_tile(w, h)
}

fn words<'a>(info: &'a Value, key: &str) -> impl Iterator<Item = &'a str> {
    info[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

impl PolyHaven {
    fn hit(&self, media: Media, slug: &str, info: &Value) -> Hit {
        Hit {
            source: self.key(),
            source_label: self.label(),
            kind: SourceKind::Cc0Library,
            media,
            id: slug.to_string(),
            name: clean(info["name"].as_str(), MAX_NAME_CHARS),
            description: clean(info["description"].as_str(), MAX_DESCRIPTION_CHARS),
            license: Some(LICENSE.to_string()),
            size: match media {
                Media::Material => Published::Tile(tile(info)),
                Media::Model => Published::Model(solid(info)),
            },
            preview: Some((
                PICTURES.to_string(),
                format!("https://{PICTURES}/asset_img/thumbs/{slug}.png?width=256&height=256"),
            )),
            page_url: Some(format!("https://{SITE}/a/{slug}")),
            fetchable: true,
        }
    }

    fn material(
        &self,
        net: &mut Net<'_>,
        id: &str,
        folder: &Path,
    ) -> Result<Downloaded, SourceError> {
        let info = net.json(
            LIBRARY_API,
            &format!("https://{LIBRARY_API}/info/{id}"),
            MAX_CATALOG_BYTES,
        )?;
        // The library's type 1 is a texture.
        if info["type"].as_i64() != Some(1) {
            return Err(SourceError::Bad("that asset is not a material".to_string()));
        }
        let files = net.json(
            LIBRARY_API,
            &format!("https://{LIBRARY_API}/files/{id}"),
            MAX_FILES_BYTES,
        )?;
        let resolution = RESOLUTIONS
            .iter()
            .find(|r| files["Diffuse"].get(**r).is_some())
            .ok_or_else(|| {
                SourceError::Malformed("the material has no base color map of 4k or less".into())
            })?;
        let (mut maps, mut bytes) = (Vec::new(), 0usize);
        for (key, name) in MAPS {
            let formats = &files[key][*resolution];
            let Some((ext, file)) = ["jpg", "png"]
                .iter()
                .find_map(|e| formats.get(*e).map(|f| (*e, f)))
            else {
                continue;
            };
            let url = file["url"].as_str().unwrap_or_default();
            let reply = net.get(&[LIBRARY_DOWNLOADS], url, MAX_DOWNLOAD_BYTES, false)?;
            let stated = file["size"].as_u64();
            if !is_image(&reply.body) || stated.is_some_and(|n| n != reply.body.len() as u64) {
                return Err(SourceError::Malformed(format!(
                    "the {key} map is not the image the library lists"
                )));
            }
            write(folder, &format!("{name}.{ext}"), &reply.body)?;
            maps.push(key.to_string());
            bytes += reply.body.len();
        }
        let published = tile(&info);
        Ok(Downloaded::Material(MaterialDownload {
            name: clean(info["name"].as_str(), MAX_NAME_CHARS),
            description: clean(info["description"].as_str(), MAX_DESCRIPTION_CHARS),
            source_url: format!("https://{SITE}/a/{id}"),
            maps,
            bytes,
            published,
            proposed: published.unwrap_or_else(|| proposed(&info)),
        }))
    }

    /// The glTF and the files it names, kept at the paths it names them by.
    fn model(&self, net: &mut Net<'_>, id: &str, folder: &Path) -> Result<Downloaded, SourceError> {
        let info = net.json(
            LIBRARY_API,
            &format!("https://{LIBRARY_API}/info/{id}"),
            MAX_CATALOG_BYTES,
        )?;
        // The library's type 2 is a model.
        if info["type"].as_i64() != Some(2) {
            return Err(SourceError::Bad("that asset is not a model".to_string()));
        }
        let files = net.json(
            LIBRARY_API,
            &format!("https://{LIBRARY_API}/files/{id}"),
            MAX_FILES_BYTES,
        )?;
        let gltf = MODEL_RESOLUTIONS
            .iter()
            .find_map(|r| files["gltf"][*r].get("gltf"))
            .ok_or_else(|| SourceError::Malformed("the model has no glTF file".to_string()))?;
        let mut wanted = vec![("model.gltf".to_string(), gltf)];
        for (path, file) in gltf["include"].as_object().into_iter().flatten() {
            if !safe_path(path) || path.eq_ignore_ascii_case("model.gltf") {
                return Err(SourceError::Malformed(
                    "the model names a file it may not".to_string(),
                ));
            }
            wanted.push((path.clone(), file));
        }
        if wanted.len() > MAX_MODEL_FILES {
            return Err(SourceError::Malformed(
                "the model names too many files".to_string(),
            ));
        }
        let mut bytes = 0usize;
        for (path, file) in wanted {
            let url = file["url"].as_str().unwrap_or_default();
            let left = MAX_DOWNLOAD_BYTES.saturating_sub(bytes);
            let reply = net.get(&[LIBRARY_DOWNLOADS], url, left, false)?;
            let fits = match path.rsplit_once('.').map(|(_, e)| e) {
                Some("jpg" | "png") => is_image(&reply.body),
                Some("gltf") => reply.body.first() == Some(&b'{'),
                _ => true,
            };
            if !fits
                || file["size"]
                    .as_u64()
                    .is_some_and(|n| n != reply.body.len() as u64)
            {
                return Err(SourceError::Malformed(
                    "a file is not what the library lists".to_string(),
                ));
            }
            if let Some(parent) = folder.join(&path).parent() {
                std::fs::create_dir_all(parent).map_err(|e| SourceError::Bad(e.to_string()))?;
            }
            write(folder, &path, &reply.body)?;
            bytes += reply.body.len();
        }
        Ok(Downloaded::Model(ModelDownload {
            name: clean(info["name"].as_str(), MAX_NAME_CHARS),
            source_url: format!("https://{SITE}/a/{id}"),
            file: "model.gltf".to_string(),
            bytes,
            published: solid(&info),
        }))
    }
}

/// A relative path of at most two plain parts, ending in a file a glTF may
/// name. Nothing that could leave the folder passes.
fn safe_path(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let plain = |p: &str| {
        (1..=100).contains(&p.len())
            && !p.starts_with('.')
            && !p.ends_with('.')
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    };
    parts.len() <= 2
        && parts.iter().all(|p| plain(p))
        && path
            .rsplit_once('.')
            .is_some_and(|(_, e)| matches!(e, "bin" | "jpg" | "png"))
}

impl SourceAdapter for PolyHaven {
    fn key(&self) -> String {
        "polyhaven".to_string()
    }

    fn label(&self) -> String {
        "Poly Haven".to_string()
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Cc0Library
    }

    fn hosts(&self) -> Vec<(String, Role)> {
        vec![
            (LIBRARY_API.to_string(), Role::Search),
            (LIBRARY_DOWNLOADS.to_string(), Role::Files),
            (PICTURES.to_string(), Role::Pictures),
        ]
    }

    fn credit(&self) -> Option<&'static str> {
        Some(CREDIT)
    }

    fn media(&self) -> &'static [Media] {
        &[Media::Material, Media::Model]
    }

    fn search(
        &self,
        net: &mut Net<'_>,
        media: Media,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Found, SourceError> {
        let kind = match media {
            Media::Material => "textures",
            Media::Model => "models",
        };
        let url = format!("https://{LIBRARY_API}/assets?t={kind}");
        let catalog = net.json(LIBRARY_API, &url, MAX_CATALOG_BYTES)?;
        let catalog = catalog
            .as_object()
            .ok_or_else(|| SourceError::Malformed("the catalog is not an object".to_string()))?;
        let mut found: Vec<(i64, &str, &Value)> = catalog
            .iter()
            .filter(|(slug, info)| {
                let mut texts = vec![slug.as_str(), info["name"].as_str().unwrap_or_default()];
                texts.extend(words(info, "tags").chain(words(info, "categories")));
                valid_slug(slug) && matches(query, &texts)
            })
            .map(|(slug, info)| {
                let downloads = info["download_count"].as_i64().unwrap_or(0);
                (downloads, slug.as_str(), info)
            })
            .collect();
        // The most downloaded first, then by name, the same on every run.
        found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
        Ok(Found {
            total: found.len(),
            hits: found
                .into_iter()
                .skip(offset)
                .take(limit)
                .map(|(_, slug, info)| self.hit(media, slug, info))
                .collect(),
        })
    }

    fn fetch(
        &self,
        net: &mut Net<'_>,
        media: Media,
        id: &str,
        folder: &Path,
    ) -> Result<Downloaded, SourceError> {
        // A texture's id is lower case; a model's may have capitals.
        let capitals = id.bytes().any(|b| b.is_ascii_uppercase());
        if !valid_slug(id) || (media == Media::Material && capitals) {
            return Err(SourceError::Bad("that is not an asset id".to_string()));
        }
        net.check(&[LIBRARY_DOWNLOADS, LIBRARY_API])?;
        match media {
            Media::Material => self.material(net, id, folder),
            Media::Model => self.model(net, id, folder),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::safe_path;

    #[test]
    fn a_model_file_path_cannot_leave_its_folder() {
        for good in ["a.bin", "textures/a_diff_1k.jpg", "textures/b.png"] {
            assert!(safe_path(good), "{good}");
        }
        for bad in [
            "",
            "../a.bin",
            "textures/../a.bin",
            "/a.bin",
            "C:/a.bin",
            "a\\b.bin",
            ".hidden.bin",
            "a/b/c.bin",
            "a.exe",
            "a.bin.",
        ] {
            assert!(!safe_path(bad), "{bad}");
        }
    }
}
