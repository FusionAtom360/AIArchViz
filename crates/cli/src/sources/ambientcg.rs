//! ambientCG (T-574): CC0 materials through its public API v3 (no key, no
//! terms to accept). Sizes are published in centimeters, 0 meaning none; a
//! download is a ZIP served from a second host, and the pictures from a
//! third. Its models publish no size and are not taken.

use std::path::Path;

use archviz_core::TileSize;
use serde_json::Value;

use super::{
    Downloaded, Found, Hit, MAX_CATALOG_BYTES, MAX_DESCRIPTION_CHARS, MAX_NAME_CHARS,
    MaterialDownload, Media, Net, Published, Role, SourceAdapter, SourceError, SourceKind, clean,
    encode_query, length_of, proposed_tile, published_tile, unzip,
};
use crate::acquire::MAX_DOWNLOAD_BYTES;

pub const API: &str = "ambientcg.com";
pub const DOWNLOADS: &str = "acg-download.struffelproductions.com";
pub const PICTURES: &str = "acg-media.struffelproductions.com";
const LICENSE: &str = "CC0 1.0";
const CENTIMETER: i64 = 10_000_000;
const INCLUDE: &str = "title,shortDescription,url,dimensions,downloads,thumbnails";
/// The sizes tried, largest first; the first within the download limit.
const SIZES: [&str; 3] = ["4K-JPG", "2K-JPG", "1K-JPG"];
/// The archive's map suffixes and the file name each is kept under.
const MAPS: [(&str, &str); 5] = [
    ("_Color", "map_diff"),
    ("_NormalGL", "map_nor_gl"),
    ("_Roughness", "map_rough"),
    ("_AmbientOcclusion", "map_ao"),
    ("_Metalness", "map_metal"),
];

pub struct AmbientCg;

fn valid_id(s: &str) -> bool {
    (1..=80).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn tile(asset: &Value) -> Option<TileSize> {
    let d = asset.get("dimensions")?;
    Some(published_tile(
        length_of(d.get("width")?, CENTIMETER)?,
        length_of(d.get("height")?, CENTIMETER)?,
    ))
}

/// The assets of one answer, and how many there are in all.
fn assets(net: &mut Net<'_>, query: &str) -> Result<(usize, Vec<Value>), SourceError> {
    let url = format!("https://{API}/api/v3/assets?{query}&include={INCLUDE}");
    let answer = net.json(API, &url, MAX_CATALOG_BYTES)?;
    let list = answer["assets"].as_array();
    let total = answer["totalResults"].as_u64();
    let (Some(list), Some(total)) = (list, total) else {
        return Err(SourceError::Malformed(
            "the reply lists no assets".to_string(),
        ));
    };
    Ok((usize::try_from(total).unwrap_or(usize::MAX), list.clone()))
}

fn page_url(id: &str) -> String {
    format!("https://{API}/a/{id}")
}

impl SourceAdapter for AmbientCg {
    fn key(&self) -> String {
        "ambientcg".to_string()
    }

    fn label(&self) -> String {
        "ambientCG".to_string()
    }

    fn kind(&self) -> SourceKind {
        SourceKind::Cc0Library
    }

    fn hosts(&self) -> Vec<(String, Role)> {
        vec![
            (API.to_string(), Role::Search),
            (DOWNLOADS.to_string(), Role::Files),
            (PICTURES.to_string(), Role::Pictures),
        ]
    }

    fn media(&self) -> &'static [Media] {
        &[Media::Material]
    }

    fn search(
        &self,
        net: &mut Net<'_>,
        media: Media,
        query: &str,
        offset: usize,
        limit: usize,
    ) -> Result<Found, SourceError> {
        if media != Media::Material {
            return Ok(Found::default());
        }
        // A limit of 0 is not one the API takes; the total is wanted anyway.
        let ask = format!(
            "type=material&q={}&sort=popular&limit={}&offset={offset}",
            encode_query(query),
            limit.max(1)
        );
        let (total, list) = assets(net, &ask)?;
        let hits = list
            .iter()
            .filter_map(|a| {
                let id = a["id"].as_str().filter(|id| valid_id(id))?;
                Some(Hit {
                    source: self.key(),
                    source_label: self.label(),
                    kind: SourceKind::Cc0Library,
                    media,
                    id: id.to_string(),
                    name: clean(a["title"].as_str(), MAX_NAME_CHARS),
                    description: clean(a["shortDescription"].as_str(), MAX_DESCRIPTION_CHARS),
                    license: Some(LICENSE.to_string()),
                    size: Published::Tile(tile(a)),
                    preview: a["thumbnails"]["256-PNG"]
                        .as_str()
                        .map(|url| (PICTURES.to_string(), url.to_string())),
                    page_url: Some(page_url(id)),
                    fetchable: true,
                })
            })
            .take(limit)
            .collect();
        Ok(Found { total, hits })
    }

    fn fetch(
        &self,
        net: &mut Net<'_>,
        media: Media,
        id: &str,
        folder: &Path,
    ) -> Result<Downloaded, SourceError> {
        if media != Media::Material {
            return Err(SourceError::Bad(
                "only materials are fetched from ambientCG".to_string(),
            ));
        }
        if !valid_id(id) {
            return Err(SourceError::Bad("that is not a material id".to_string()));
        }
        net.check(&[DOWNLOADS, API])?;
        let (_, list) = assets(net, &format!("id={id}"))?;
        let asset = list
            .iter()
            .find(|a| a["id"].as_str() == Some(id))
            .ok_or_else(|| SourceError::Bad("there is no such material".to_string()))?;
        let downloads = asset["downloads"].as_array();
        let pick = SIZES.iter().find_map(|size| {
            downloads.into_iter().flatten().find(|d| {
                d["attributes"].as_str() == Some(size)
                    && d["size"]
                        .as_u64()
                        .is_some_and(|n| n <= MAX_DOWNLOAD_BYTES as u64)
            })
        });
        let url = pick.and_then(|d| d["url"].as_str()).ok_or_else(|| {
            SourceError::Malformed(
                "no JPEG archive within the download limit is listed".to_string(),
            )
        })?;
        // The API's host redirects to the download host; both are approved.
        let reply = net.get(&[API, DOWNLOADS], url, MAX_DOWNLOAD_BYTES, false)?;
        let found = unzip::extract_maps(&reply.body, &MAPS, folder, unzip::LIMITS)?;
        if found.first() != Some(&"_Color") {
            return Err(SourceError::Malformed(
                "the archive has no base color map".to_string(),
            ));
        }
        let published = tile(asset);
        Ok(Downloaded::Material(MaterialDownload {
            name: clean(asset["title"].as_str(), MAX_NAME_CHARS),
            description: clean(asset["shortDescription"].as_str(), MAX_DESCRIPTION_CHARS),
            source_url: page_url(id),
            maps: found
                .iter()
                .map(|s| s.trim_start_matches('_').to_string())
                .collect(),
            bytes: reply.body.len(),
            published,
            proposed: published.unwrap_or_else(|| proposed_tile(1, 1)),
        }))
    }
}
