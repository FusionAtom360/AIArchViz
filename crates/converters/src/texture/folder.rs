//! The local-folder import: file names read as maps, each converted.

use super::*;

/// What the owner says about a folder of maps when importing it (10.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderImport {
    /// The physical size of one repeat of the texture (10.2).
    pub tile_size: TileSize,
    pub license_class: LicenseClass,
    /// The license's name or text as the source gives it.
    pub license: String,
    /// Whether the license lets the files go into a delivered Scene Package;
    /// None means unknown, which exports like a refusal (10.4).
    pub may_package: Option<bool>,
    /// Where the material was bought or found, in the owner's words. It is
    /// recorded in the asset's converter log; the System does not verify it.
    pub source_note: String,
    /// How a normal map is written when its file name does not say.
    pub normal_default: NormalConvention,
}

/// A texture set that was imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportedTextureSet {
    /// The texture-set asset, ready for `texture_set_problems`.
    pub asset: Asset,
    /// How the pixel aspect compares with the tile's (10.2).
    pub scale: TextureScale,
    /// Maps whose opposite edges disagree, with the seam score in parts per
    /// million. A warning the user may accept (10.3).
    pub seam_warnings: Vec<(MapKind, u32)>,
    /// Files in the folder that were not imported, with the reason.
    pub skipped: Vec<String>,
    /// The files written to the store, one per map, named by content hash.
    pub stored: Vec<PathBuf>,
    /// The mean of the base color map, sRGB: the Proxy color (10.2).
    pub base_color: [u8; 3],
    pub isolation: Isolation,
}

/// What importing a folder came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderOutcome {
    Imported(Box<ImportedTextureSet>),
    /// The pixel aspect is more than 2% from the tile's (10.2): the material
    /// becomes a Proxy with this base color, the mean of its base color map.
    /// Nothing is stored.
    Downgraded {
        base_color: [u8; 3],
        deviation_ppm: u64,
        log: Vec<String>,
    },
}

/// Which map a file name stands for, and the normal-map convention it names.
/// The last words of the name decide: `Wood_BaseColor`, `Wood_Normal`,
/// `Wood_NormalDX`, `Wood_Normal_GL`, `Wood_ao`.
pub(super) fn classify_name(stem: &str) -> Option<(MapKind, Option<NormalConvention>)> {
    let lower = stem.to_ascii_lowercase();
    let mut words: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    // A resolution at the end (`_4k`) says nothing about the map.
    let resolution = |w: &str| {
        w.strip_suffix('k')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    while words.last().is_some_and(|w| resolution(w)) {
        words.pop();
    }
    let last = *words.last()?;
    let before = words.len().checked_sub(2).map(|i| words[i]);
    let is_normal = |w: &str| matches!(w, "normal" | "nrm" | "nor");
    let convention = |w: &str| match w {
        "gl" | "opengl" => Some(NormalConvention::OpenGl),
        "dx" | "directx" => Some(NormalConvention::DirectX),
        _ => None,
    };
    Some(match last {
        "basecolor" | "albedo" | "diffuse" | "diff" | "color" | "col" => (MapKind::BaseColor, None),
        "ambientocclusion" | "occlusion" | "ao" => (MapKind::AmbientOcclusion, None),
        "roughness" | "rough" => (MapKind::Roughness, None),
        "metallic" | "metalness" | "metal" => (MapKind::Metallic, None),
        "displacement" | "height" | "disp" => (MapKind::Height, None),
        w if is_normal(w) => (MapKind::Normal, None),
        "normalgl" | "nrmgl" | "norgl" => (MapKind::Normal, Some(NormalConvention::OpenGl)),
        "normaldx" | "nrmdx" | "nordx" => (MapKind::Normal, Some(NormalConvention::DirectX)),
        w if convention(w).is_some() && before.is_some_and(is_normal) => {
            (MapKind::Normal, convention(w))
        }
        _ => return None,
    })
}

/// A file whose name stands for a map.
struct FoundMap {
    /// How many folders below the imported one it is.
    depth: usize,
    path: PathBuf,
    convention: Option<NormalConvention>,
}

/// What is in a folder and the folders under it.
#[derive(Default)]
struct Below {
    /// Each file's depth and its path from the folder with `/` separators,
    /// nearest the top first and then by path.
    files: Vec<(usize, String)>,
    /// A line for each subfolder that cannot be read.
    unread: Vec<String>,
}

/// Every file in `folder` and the folders under it. Links are not followed,
/// so the walk ends.
fn files_below(folder: &Path) -> std::io::Result<Below> {
    let mut below = Below::default();
    let mut folders = vec![(0, String::new())];
    while let Some((depth, prefix)) = folders.pop() {
        let entries = std::fs::read_dir(folder.join(&prefix))
            .and_then(|entries| entries.collect::<std::io::Result<Vec<_>>>());
        let entries = match entries {
            Ok(entries) => entries,
            Err(e) if depth == 0 => return Err(e),
            Err(e) => {
                below
                    .unread
                    .push(format!("{prefix}: cannot be read ({e}), so not imported"));
                continue;
            }
        };
        for entry in entries {
            let kind = entry.file_type()?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if kind.is_dir() {
                folders.push((depth + 1, format!("{name}/")));
            } else if kind.is_file() {
                below.files.push((depth, name));
            }
        }
    }
    below.files.sort();
    below.unread.sort();
    Ok(below)
}

/// Import a folder of PNG and JPEG maps you already own, subfolders included:
/// convert each map in the sandbox, check the set against its tile, store the PNGs by content
/// hash under `store`, and build the texture-set asset with the license class
/// and the source note recorded (10.3, 10.4).
///
/// Of two files for one map, the one nearer the top is taken; two at the same
/// depth are an error (Q-361).
///
/// Nothing is stored unless every map converts and the set fits its tile.
pub fn import_texture_folder(
    config: &TextureConfig,
    folder: &Path,
    request: &FolderImport,
    store: &Path,
) -> Result<FolderOutcome, TextureImportError> {
    let io =
        |what: &Path, e: std::io::Error| TextureImportError::Io(format!("{}: {e}", what.display()));
    let below = files_below(folder).map_err(|e| io(folder, e))?;

    let mut skipped = below.unread;
    // `files` runs from the top of the folder downwards, so the first file
    // found for a map is the nearest, and only its own depth can rival it.
    let mut picks: BTreeMap<MapKind, Vec<FoundMap>> = BTreeMap::new();
    for (depth, name) in below.files {
        let file = name.rsplit_once('/').map_or(name.as_str(), |(_, f)| f);
        let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        let image = matches!(ext.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg");
        match classify_name(stem) {
            Some((kind, convention)) if image => {
                let same = picks.entry(kind).or_default();
                if same.first().is_some_and(|first| first.depth < depth) {
                    skipped.push(format!(
                        "{name}: not imported, a {} map is nearer the top",
                        kind.name()
                    ));
                } else {
                    same.push(FoundMap {
                        depth,
                        path: folder.join(&name),
                        convention,
                    });
                }
            }
            Some(_) => skipped.push(format!("{name}: not a PNG or JPEG, so not imported")),
            None => skipped.push(format!("{name}: not a texture map, so not imported")),
        }
    }
    if let Some((kind, _)) = picks.iter().find(|(_, files)| files.len() > 1) {
        return Err(TextureImportError::AmbiguousMap(*kind));
    }
    if !picks.contains_key(&MapKind::BaseColor) {
        return Err(TextureImportError::NoBaseColor);
    }

    let mut converted: BTreeMap<MapKind, ConvertedMap> = BTreeMap::new();
    let mut isolation = Isolation::AppContainer;
    for (kind, files) in &picks {
        let found = &files[0];
        let convention = found.convention.unwrap_or(request.normal_default);
        let map = convert_map(config, *kind, &found.path, convention)?;
        if let Some(base) = converted.get(&MapKind::BaseColor)
            && base.report.source != map.report.source
        {
            return Err(TextureImportError::SourceSizesDiffer {
                kind: *kind,
                expected: base.report.source,
                found: map.report.source,
            });
        }
        if map.isolation == Isolation::JobOnly {
            isolation = Isolation::JobOnly;
        }
        converted.insert(*kind, map);
    }

    let base = &converted[&MapKind::BaseColor];
    let mean = base.report.mean;
    let mut log = vec![
        format!("source note: {}", request.source_note),
        format!("license: {}", request.license),
    ];
    for map in converted.values() {
        log.extend(map.log.iter().cloned());
    }
    let scale = match decide_texture(base.report.source, &request.tile_size, mean) {
        TextureDecision::Normalized(scale) => scale,
        TextureDecision::Downgraded {
            base_color,
            deviation_ppm,
        } => {
            log.push(format!(
                "texture aspect differs from the tile aspect by {}, beyond the 2% tolerance; the material becomes a Proxy",
                percent(u32::try_from(deviation_ppm).unwrap_or(u32::MAX))
            ));
            return Ok(FolderOutcome::Downgraded {
                base_color,
                deviation_ppm,
                log,
            });
        }
        TextureDecision::Rejected(e) => return Err(TextureImportError::Texture(e)),
    };
    if let Some(line) = scale.log_entry(base.report.source, &request.tile_size) {
        log.push(line);
    }
    let mut seam_warnings = Vec::new();
    for (kind, map) in &converted {
        if map.report.seam_ppm > SEAM_WARNING_PPM {
            seam_warnings.push((*kind, map.report.seam_ppm));
            log.push(format!(
                "seam warning: the {} map's opposite edges differ by {}",
                kind.name(),
                percent(map.report.seam_ppm)
            ));
        }
    }

    std::fs::create_dir_all(store).map_err(|e| io(store, e))?;
    let mut stored = Vec::new();
    for map in converted.values() {
        let hex = map
            .map
            .content_hash
            .as_str()
            .strip_prefix("sha256:")
            .unwrap_or_else(|| map.map.content_hash.as_str());
        let path = store.join(format!("{hex}.png"));
        if !path.exists() {
            let partial = store.join(format!("{hex}.partial"));
            std::fs::write(&partial, &map.png).map_err(|e| io(&partial, e))?;
            std::fs::rename(&partial, &path).map_err(|e| io(&path, e))?;
        }
        stored.push(path);
    }

    let maps: BTreeMap<MapKind, TextureMap> = converted
        .iter()
        .map(|(kind, map)| (*kind, map.map.clone()))
        .collect();
    let content_hash: ContentHash = texture_set_hash(&maps);
    let asset = Asset {
        content_hash,
        source_url: None,
        license: request.license.clone(),
        fidelity: Fidelity::Library,
        converter_log: log,
        license_class: request.license_class,
        license_override_note: None,
        may_package: request.may_package,
        provenance: AssetProvenance::default(),
        kind: AssetKind::TextureSet,
        maps,
    };
    Ok(FolderOutcome::Imported(Box::new(ImportedTextureSet {
        asset,
        scale,
        seam_warnings,
        skipped,
        stored,
        // The worker reports a mean for every base color map.
        base_color: mean.unwrap_or(ProxyValues::default().base_color),
        isolation,
    })))
}
