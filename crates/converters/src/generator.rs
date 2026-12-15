//! Mesh generators: one photo and one declared dimension in, a normalized
//! Generated mesh out (spec 10.2, 10.6, D-18).
//!
//! A generator is an optional external process (C6), never a runtime
//! dependency. It returns the bytes of an ASCII OBJ in millimeters (z up, the
//! scale arbitrary). Core parses it again, so nothing a generator says about
//! its own output is trusted, then scales it uniformly so the declared axis
//! equals the declared length exactly (`normalize_to_axis`). The other two
//! extents are the generator's own: they are Proposed values (9.2) and carry
//! no authority.
//!
//! Generators redraw the source image, so the asset has fidelity Generated,
//! license class Unknown and no packaging permission: it is blocked until the
//! user records an override note (10.4), and it exports as its Proxy box until
//! the user says its license permits packaging.

use std::path::PathBuf;

use archviz_core::{
    Asset, AssetProvenance, ContentHash, Fidelity, ImportedMesh, Length, LicenseClass,
    MAX_OBJ_BYTES, MeshError, NormalizeError, Ratio, ScaleAxis, TRIANGLE_BUDGET, format_length,
    normalize_to_axis, parse_obj_mm,
};
use sha2::{Digest, Sha256};

use crate::convert::{ImportError, Input, Tool, run_tool_bytes};
use crate::sandbox::{IsolationPolicy, Limits};

/// The largest input image accepted, in bytes.
pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// Which model made a mesh, as recorded in provenance (10.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratorId {
    pub model: String,
    pub version: String,
}

impl std::fmt::Display for GeneratorId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}", self.model, self.version)
    }
}

/// Where a generator runs. A hosted one sends its input to a provider, which
/// is a T3 network call with the 9.5 disclosure, and any charge is T4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locality {
    Local,
    Hosted,
}

/// One photo and the one dimension known about the object in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenerateInput {
    /// A PNG or JPEG file. A cut-out with an alpha channel gives the best result.
    pub image: Vec<u8>,
    /// The axis of the model the declared length is on (z is up).
    pub axis: ScaleAxis,
    /// The declared length, from the user or a cited spec (10.2), never read
    /// off the image.
    pub length: Length,
    pub seed: u64,
    /// Where the image came from, recorded as provenance.
    pub source_urls: Vec<String>,
}

/// Why a generation did not produce a model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenerateError {
    /// The input was refused before any generator ran.
    InvalidInput(&'static str),
    /// The run failed or core rejected the output.
    Run(ImportError),
    /// The mesh cannot be scaled to the declared length.
    Normalize(NormalizeError),
    /// No hosted provider is configured. Nothing was sent.
    HostedNotConfigured,
}

impl std::fmt::Display for GenerateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GenerateError::InvalidInput(why) => write!(f, "the input was refused: {why}"),
            GenerateError::Run(e) => write!(f, "{e}"),
            GenerateError::Normalize(e) => write!(f, "{e}"),
            GenerateError::HostedNotConfigured => {
                f.write_str("no hosted generator is configured; nothing was sent")
            }
        }
    }
}

impl std::error::Error for GenerateError {}

/// A generator of meshes from a photo.
pub trait MeshGenerator {
    fn id(&self) -> GeneratorId;
    fn locality(&self) -> Locality;
    /// The generator's OBJ (millimeters, z up) for `input`. The bytes are not
    /// trusted: `generate_model` has core parse them.
    fn generate(&self, input: &GenerateInput) -> Result<Vec<u8>, GenerateError>;
}

/// A mesh core accepted, scaled to its declared length, with its asset record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedModel {
    /// The generator's mesh as core re-parsed it, before scaling.
    pub mesh: ImportedMesh,
    /// The uniform scale taking `mesh` to `extents`.
    pub scale: Ratio,
    /// The scaled bounding box. The declared axis is exact; the other two
    /// are Proposed (9.2).
    pub extents: [Length; 3],
    /// Fidelity Generated, license class Unknown, packaging permission unknown.
    pub asset: Asset,
}

/// `sha256:` and the SHA-256 of `bytes` in lowercase hex.
pub fn sha256_content_hash(bytes: &[u8]) -> ContentHash {
    let digest = Sha256::digest(bytes);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    ContentHash::parse(&format!("sha256:{hex}")).unwrap_or_else(|| unreachable!())
}

fn check_input(input: &GenerateInput) -> Result<(), GenerateError> {
    let png = input.image.starts_with(b"\x89PNG\r\n\x1a\n");
    let jpeg = input.image.starts_with(&[0xFF, 0xD8, 0xFF]);
    if input.image.is_empty() {
        return Err(GenerateError::InvalidInput("the image is empty"));
    }
    if input.image.len() > MAX_IMAGE_BYTES {
        return Err(GenerateError::InvalidInput("the image is too large"));
    }
    if !png && !jpeg {
        return Err(GenerateError::InvalidInput(
            "the image is not a PNG or JPEG",
        ));
    }
    if input.length.nanometers() <= 0 {
        return Err(GenerateError::InvalidInput(
            "the declared length is not positive",
        ));
    }
    Ok(())
}

fn axis_name(axis: ScaleAxis) -> &'static str {
    match axis {
        ScaleAxis::X => "x",
        ScaleAxis::Y => "y",
        ScaleAxis::Z => "z",
    }
}

/// Run `generator` on `input`, re-validate its output with core and scale it
/// so the declared axis equals the declared length (10.2, 10.6).
pub fn generate_model(
    generator: &dyn MeshGenerator,
    input: &GenerateInput,
) -> Result<GeneratedModel, GenerateError> {
    check_input(input)?;
    let id = generator.id();
    let bytes = generator.generate(input)?;
    if bytes.len() > MAX_OBJ_BYTES {
        return Err(GenerateError::Run(ImportError::Mesh(MeshError::TooLarge)));
    }
    let mesh = parse_obj_mm(&bytes, TRIANGLE_BUDGET)
        .map_err(|e| GenerateError::Run(ImportError::Mesh(e)))?;
    let measured = mesh
        .extents()
        .map_err(|e| GenerateError::Run(ImportError::Mesh(e)))?;
    let anchored =
        normalize_to_axis(measured, input.axis, input.length).map_err(GenerateError::Normalize)?;

    let name = axis_name(input.axis);
    let others: Vec<&str> = [ScaleAxis::X, ScaleAxis::Y, ScaleAxis::Z]
        .into_iter()
        .filter(|a| *a != input.axis)
        .map(axis_name)
        .collect();
    let input_hash = sha256_content_hash(&input.image);
    let log = vec![
        format!(
            "generated by {id} (seed {}) from an input with hash {}",
            input.seed,
            input_hash.as_str()
        ),
        format!(
            "scaled uniformly by {}/{} so {name} is the declared length {}",
            anchored.scale.numerator,
            anchored.scale.denominator,
            format_length(input.length)
        ),
        format!(
            "{} and {} are Proposed: the generator drew them, no source declares them",
            others.first().copied().unwrap_or(""),
            others.get(1).copied().unwrap_or("")
        ),
    ];
    let asset = Asset {
        content_hash: sha256_content_hash(&bytes),
        source_url: input.source_urls.first().cloned(),
        license: format!("Generated by {id} from an image of unknown license"),
        fidelity: Fidelity::Generated,
        converter_log: log,
        license_class: LicenseClass::Unknown,
        license_override_note: None,
        may_package: None,
        provenance: AssetProvenance {
            source_urls: input.source_urls.clone(),
            generator: Some(id.to_string()),
            seed: Some(input.seed),
            input_hash: Some(input_hash),
        },
        kind: Default::default(),
        maps: Default::default(),
    };
    Ok(GeneratedModel {
        mesh,
        scale: anchored.scale,
        extents: anchored.extents,
        asset,
    })
}

/// A hosted generator. This is a stub (D-18): no provider is wired in, so it
/// never sends anything. A real one is a T3 call with the 9.5 disclosure and
/// a T4 charge, so it needs its own approval path before it exists.
#[derive(Debug, Clone)]
pub struct HostedGenerator {
    provider: String,
}

impl HostedGenerator {
    pub fn new(provider: &str) -> HostedGenerator {
        HostedGenerator {
            provider: provider.to_string(),
        }
    }
}

impl MeshGenerator for HostedGenerator {
    fn id(&self) -> GeneratorId {
        GeneratorId {
            model: format!("hosted:{}", self.provider),
            version: "stub".into(),
        }
    }

    fn locality(&self) -> Locality {
        Locality::Hosted
    }

    fn generate(&self, _input: &GenerateInput) -> Result<Vec<u8>, GenerateError> {
        Err(GenerateError::HostedNotConfigured)
    }
}

/// Where the local generator's runtime and model are, and how a run is limited.
#[derive(Debug, Clone)]
pub struct LocalConfig {
    /// The Python of the generator's own environment.
    pub python: PathBuf,
    /// The text `python --version` must contain, for example "Python 3.11".
    pub python_version: String,
    /// The model's source folder (TripoSR, MIT).
    pub model_dir: PathBuf,
    /// The model's weights: `config.yaml`, `model.ckpt` and `hf-home/`, so a
    /// run needs no network.
    pub weights_dir: PathBuf,
    pub id: GeneratorId,
    pub limits: Limits,
    pub policy: IsolationPolicy,
    pub scratch_root: PathBuf,
}

impl LocalConfig {
    /// The chosen model (TripoSR, DEC-48) at its pinned version, with limits
    /// sized for a GPU run: ten minutes and 24 GiB.
    pub fn new(python: PathBuf, model_dir: PathBuf, weights_dir: PathBuf) -> LocalConfig {
        LocalConfig {
            python,
            python_version: "Python 3.11".into(),
            model_dir,
            weights_dir,
            id: GeneratorId {
                model: "TripoSR".into(),
                version: "107cefd (model.ckpt sha256 429e2c6b)".into(),
            },
            limits: Limits {
                wall_time: std::time::Duration::from_secs(600),
                memory_bytes: 24 * 1024 * 1024 * 1024,
                max_processes: 8,
            },
            // The GPU, the model folders and the Python environment sit outside
            // what an AppContainer can read (DEC-48), so the job object alone.
            policy: IsolationPolicy::JobOnly,
            scratch_root: std::env::temp_dir(),
        }
    }

    /// From `ARCHVIZ_GENERATOR_PYTHON`, `ARCHVIZ_GENERATOR_MODEL_DIR` and
    /// `ARCHVIZ_GENERATOR_WEIGHTS_DIR`, or None when any is unset.
    pub fn from_env() -> Option<LocalConfig> {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
        Some(LocalConfig::new(
            var("ARCHVIZ_GENERATOR_PYTHON")?,
            var("ARCHVIZ_GENERATOR_MODEL_DIR")?,
            var("ARCHVIZ_GENERATOR_WEIGHTS_DIR")?,
        ))
    }
}

const TRIPOSR_SCRIPT: &str = include_str!("../scripts/gen_triposr.py");

/// The local runner: a fixed script in the generator's Python, one image and
/// one seed in a fresh work directory, no network (the Hugging Face libraries
/// are told to stay offline), and the job-object limits of T-503.
#[derive(Debug, Clone)]
pub struct LocalGenerator {
    config: LocalConfig,
    script: &'static str,
}

impl LocalGenerator {
    pub fn new(config: LocalConfig) -> LocalGenerator {
        LocalGenerator {
            config,
            script: TRIPOSR_SCRIPT,
        }
    }

    /// A runner of a script of the caller's (tests only).
    #[cfg(test)]
    pub(crate) fn with_script(config: LocalConfig, script: &'static str) -> LocalGenerator {
        LocalGenerator { config, script }
    }
}

impl MeshGenerator for LocalGenerator {
    fn id(&self) -> GeneratorId {
        self.config.id.clone()
    }

    fn locality(&self) -> Locality {
        Locality::Local
    }

    fn generate(&self, input: &GenerateInput) -> Result<Vec<u8>, GenerateError> {
        let c = &self.config;
        let seed = input.seed.to_string();
        let env = [
            (
                "ARCHVIZ_MODEL_DIR".to_string(),
                c.model_dir.display().to_string(),
            ),
            (
                "ARCHVIZ_WEIGHTS_DIR".to_string(),
                c.weights_dir.display().to_string(),
            ),
            (
                "HF_HOME".to_string(),
                c.weights_dir.join("hf-home").display().to_string(),
            ),
            ("HF_HUB_OFFLINE".to_string(), "1".to_string()),
            ("TRANSFORMERS_OFFLINE".to_string(), "1".to_string()),
            (
                "HF_HUB_DISABLE_SYMLINKS_WARNING".to_string(),
                "1".to_string(),
            ),
        ];
        let (bytes, _isolation) = run_tool_bytes(
            &c.limits,
            &c.scratch_root,
            &Tool {
                program: &c.python,
                policy: c.policy,
                version_args: &["--version"],
                expected_version: &c.python_version,
                args: &["-I", "gen_mesh.py"],
                script: ("gen_mesh.py", self.script),
                input: Input::Bytes(&input.image),
                input_name: "input.img",
                extra_files: &[("seed.txt", seed.as_bytes())],
                extra_env: &env,
            },
        )
        .map_err(GenerateError::Run)?;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use archviz_core::{ContentHash, Fidelity, LicenseClass, MeshError, ScaleAxis, check_license};
    use std::cell::Cell;
    use std::time::Duration;

    const IN_96: i64 = 2_438_400_000; // 96 in, the Tormach 1100M system height.

    fn len(nm: i64) -> Length {
        Length::from_nanometers(nm)
    }

    /// A box of 100 x 200 x 300 mm as the OBJ text a generator writes.
    fn box_obj() -> Vec<u8> {
        let mut s = String::new();
        for i in 0..8 {
            let p = [0, 1, 2].map(|a| {
                let hi = i >> a & 1 == 1;
                [100, 200, 300][a] * i32::from(hi)
            });
            s.push_str(&format!(
                "v {}.000000 {}.000000 {}.000000\n",
                p[0], p[1], p[2]
            ));
        }
        for t in [
            [1, 3, 2],
            [2, 3, 4],
            [5, 6, 7],
            [6, 8, 7],
            [1, 2, 5],
            [2, 6, 5],
            [3, 7, 4],
            [4, 7, 8],
            [1, 5, 3],
            [3, 5, 7],
            [2, 4, 6],
            [4, 8, 6],
        ] {
            s.push_str(&format!("f {} {} {}\n", t[0], t[1], t[2]));
        }
        s.into_bytes()
    }

    fn png() -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
        v.extend_from_slice(&[0; 32]);
        v
    }

    fn input() -> GenerateInput {
        GenerateInput {
            image: png(),
            axis: ScaleAxis::Z,
            length: len(IN_96),
            seed: 7,
            source_urls: vec!["https://tormach.com/machines/mills/1100m.html".into()],
        }
    }

    struct Fake {
        reply: Result<Vec<u8>, ImportError>,
        calls: Cell<u32>,
    }

    impl Fake {
        fn ok() -> Fake {
            Fake {
                reply: Ok(box_obj()),
                calls: Cell::new(0),
            }
        }
    }

    impl MeshGenerator for Fake {
        fn id(&self) -> GeneratorId {
            GeneratorId {
                model: "Fake".into(),
                version: "1.0".into(),
            }
        }
        fn locality(&self) -> Locality {
            Locality::Local
        }
        fn generate(&self, _input: &GenerateInput) -> Result<Vec<u8>, GenerateError> {
            self.calls.set(self.calls.get() + 1);
            self.reply.clone().map_err(GenerateError::Run)
        }
    }

    #[test]
    fn a_photo_and_one_declared_height_give_a_normalized_generated_model() {
        let m = generate_model(&Fake::ok(), &input()).unwrap();
        // The declared axis is exact; 8.128 is 2438.4 / 300.
        assert_eq!(
            m.extents,
            [len(812_800_000), len(1_625_600_000), len(IN_96)]
        );
        assert_eq!(m.scale.numerator, IN_96);
        assert_eq!(m.scale.denominator, 300_000_000);
        assert_eq!(m.asset.fidelity, Fidelity::Generated);
        // The mesh is the generator's, unscaled, as core re-parsed it.
        assert_eq!(
            m.mesh.extents().unwrap(),
            [len(100_000_000), len(200_000_000), len(300_000_000)]
        );
    }

    #[test]
    fn provenance_records_model_seed_input_hash_and_sources() {
        let m = generate_model(&Fake::ok(), &input()).unwrap();
        let p = &m.asset.provenance;
        assert_eq!(p.generator.as_deref(), Some("Fake 1.0"));
        assert_eq!(p.seed, Some(7));
        assert_eq!(p.input_hash, Some(sha256_content_hash(&png())));
        assert_eq!(
            p.source_urls,
            vec!["https://tormach.com/machines/mills/1100m.html".to_string()]
        );
        assert_eq!(m.asset.content_hash, sha256_content_hash(&box_obj()));
    }

    #[test]
    fn the_input_hash_is_the_standard_sha256_of_the_image() {
        // sha256("abc"), the FIPS 180-2 test vector.
        assert_eq!(
            sha256_content_hash(b"abc"),
            ContentHash::parse(
                "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            )
            .unwrap()
        );
    }

    #[test]
    fn a_generated_model_is_blocked_until_the_user_records_a_license_note() {
        let m = generate_model(&Fake::ok(), &input()).unwrap();
        assert_eq!(m.asset.license_class, LicenseClass::Unknown);
        assert_eq!(m.asset.may_package, None);
        assert!(check_license(&m.asset).is_err());
    }

    #[test]
    fn the_converter_log_says_what_was_done_and_what_is_proposed() {
        let m = generate_model(&Fake::ok(), &input()).unwrap();
        let log = m.asset.converter_log.join("\n");
        assert!(log.contains("generated by Fake 1.0 (seed 7)"), "{log}");
        assert!(log.contains("scaled uniformly"), "{log}");
        assert!(log.contains("z is the declared length"), "{log}");
        assert!(log.contains("x and y are Proposed"), "{log}");
    }

    #[test]
    fn the_same_input_gives_the_same_model() {
        let g = Fake::ok();
        assert_eq!(
            generate_model(&g, &input()).unwrap(),
            generate_model(&g, &input()).unwrap()
        );
    }

    #[test]
    fn a_bad_input_is_refused_before_the_generator_runs() {
        let g = Fake::ok();
        let mut not_image = input();
        not_image.image = b"GIF89a....".to_vec();
        let mut empty = input();
        empty.image = Vec::new();
        let mut huge = input();
        huge.image = png();
        huge.image.resize(MAX_IMAGE_BYTES + 1, 0);
        let mut zero = input();
        zero.length = len(0);
        let mut negative = input();
        negative.length = len(-1);
        for bad in [not_image, empty, huge, zero, negative] {
            assert!(
                matches!(
                    generate_model(&g, &bad),
                    Err(GenerateError::InvalidInput(_))
                ),
                "{bad:?}"
            );
        }
        assert_eq!(g.calls.get(), 0);
    }

    #[test]
    fn jpeg_and_png_are_the_only_image_formats() {
        let mut jpeg = input();
        jpeg.image = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 0];
        assert!(generate_model(&Fake::ok(), &jpeg).is_ok());
    }

    #[test]
    fn output_core_rejects_is_a_failed_generation() {
        let garbage = Fake {
            reply: Ok(b"this is not a mesh\n".to_vec()),
            calls: Cell::new(0),
        };
        assert!(matches!(
            generate_model(&garbage, &input()),
            Err(GenerateError::Run(ImportError::Mesh(_)))
        ));
        // A mesh with no height.
        let flat = Fake {
            reply: Ok(b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n".to_vec()),
            calls: Cell::new(0),
        };
        assert_eq!(
            generate_model(&flat, &input()).unwrap_err(),
            GenerateError::Run(ImportError::Mesh(MeshError::FlatMesh))
        );
    }

    #[test]
    fn a_failed_run_is_passed_on_unchanged() {
        for e in [ImportError::TimedOut, ImportError::InputTooLarge] {
            let g = Fake {
                reply: Err(e.clone()),
                calls: Cell::new(0),
            };
            assert_eq!(
                generate_model(&g, &input()).unwrap_err(),
                GenerateError::Run(e)
            );
        }
    }

    #[test]
    fn the_hosted_stub_sends_nothing_and_makes_nothing() {
        let h = HostedGenerator::new("example-provider");
        assert_eq!(h.locality(), Locality::Hosted);
        assert_eq!(
            generate_model(&h, &input()).unwrap_err(),
            GenerateError::HostedNotConfigured
        );
    }

    #[test]
    fn a_missing_python_is_reported() {
        let dir = std::env::temp_dir();
        let mut config = LocalConfig::new(
            dir.join("no-such-python.exe"),
            dir.join("model"),
            dir.join("weights"),
        );
        config.scratch_root = dir;
        assert!(matches!(
            generate_model(&LocalGenerator::new(config), &input()),
            Err(GenerateError::Run(ImportError::ToolMissing(_)))
        ));
    }

    /// A system Python, standing in for the generator's runtime, or None.
    #[cfg(windows)]
    fn system_python() -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        let found = std::env::split_paths(&path)
            .map(|d| d.join("python.exe"))
            .find(|p| p.exists() && !p.to_string_lossy().contains("WindowsApps"));
        if found.is_none() {
            eprintln!("SKIPPED: no python.exe on PATH for the local generator runner tests");
        }
        found
    }

    /// A runner of a test script (never user input) under the job object.
    #[cfg(windows)]
    fn scripted(python: PathBuf, script: &'static str, wall_ms: u64) -> LocalGenerator {
        let dir = std::env::temp_dir();
        let mut config = LocalConfig::new(python, dir.join("model"), dir.join("weights"));
        config.python_version = "Python 3".into();
        config.policy = IsolationPolicy::JobOnly;
        config.limits.wall_time = Duration::from_millis(wall_ms);
        config.limits.memory_bytes = 2 * 1024 * 1024 * 1024;
        LocalGenerator::with_script(config, script)
    }

    #[cfg(windows)]
    #[test]
    fn the_runner_hands_the_script_the_image_and_the_seed_and_reads_its_mesh() {
        let Some(python) = system_python() else {
            return;
        };
        let g = scripted(
            python,
            "seed = int(open('seed.txt').read())\n\
             n = len(open('input.img', 'rb').read())\n\
             x, y = float(seed), float(n)\n\
             pts = [(a, b, c) for a in (0, x) for b in (0, y) for c in (0.0, 300.0)]\n\
             open('output.obj', 'w').write(''.join('v %f %f %f\\n' % p for p in pts)\n\
             + 'f 1 2 4\\nf 1 4 3\\nf 5 6 8\\nf 5 8 7\\nf 1 5 6\\nf 1 6 2\\n')\n",
            60_000,
        );
        let m = generate_model(&g, &input()).unwrap();
        assert_eq!(
            m.mesh.extents().unwrap(),
            [len(7_000_000), len(40_000_000), len(300_000_000)]
        );
        assert_eq!(m.extents.get(2), Some(&len(IN_96)));
    }

    /// Gate G-10 (S-6): the Tormach 1100M spec-sheet photo and its 96 in
    /// system height, through the real model on the GPU. Set
    /// `ARCHVIZ_G10_PHOTO` (a PNG cut-out) and the `ARCHVIZ_GENERATOR_*`
    /// variables; the photo is a manufacturer image of unknown license and
    /// stays out of the repository (10.4).
    #[cfg(windows)]
    #[test]
    fn the_real_photo_gives_a_model_with_the_declared_height() {
        let (Some(config), Ok(photo)) =
            (LocalConfig::from_env(), std::env::var("ARCHVIZ_G10_PHOTO"))
        else {
            eprintln!(
                "SKIPPED: set ARCHVIZ_G10_PHOTO and ARCHVIZ_GENERATOR_PYTHON, _MODEL_DIR and _WEIGHTS_DIR to run G-10"
            );
            return;
        };
        let started = std::time::Instant::now();
        let input = GenerateInput {
            image: std::fs::read(photo).unwrap(),
            axis: ScaleAxis::Z,
            length: len(IN_96),
            seed: 42,
            source_urls: vec!["https://tormach.com/machines/mills/1100m.html".into()],
        };
        let m = generate_model(&LocalGenerator::new(config), &input).unwrap();
        println!("G-10 {:.1}s", started.elapsed().as_secs_f32());
        println!("G-10 triangles {}", m.mesh.triangles.len());
        println!(
            "G-10 mesh box (nm): {:?}",
            m.mesh.extents().unwrap().map(Length::nanometers)
        );
        println!(
            "G-10 normalized box (mm): {:?}",
            m.extents.map(|l| l.nanometers() as f64 / 1e6)
        );
        for l in &m.asset.converter_log {
            println!("G-10 log: {l}");
        }
        assert_eq!(m.extents.get(2), Some(&len(IN_96)));
        assert_eq!(m.asset.fidelity, Fidelity::Generated);
    }

    #[cfg(windows)]
    #[test]
    fn a_crashing_runner_is_a_failed_generation() {
        let Some(python) = system_python() else {
            return;
        };
        let g = scripted(python, "import sys\nsys.exit(3)\n", 60_000);
        assert!(matches!(
            generate_model(&g, &input()),
            Err(GenerateError::Run(ImportError::ToolFailed {
                exit_code: 3,
                ..
            }))
        ));
    }

    #[cfg(windows)]
    #[test]
    fn a_hung_runner_is_stopped_at_the_wall_time() {
        let Some(python) = system_python() else {
            return;
        };
        let g = scripted(python, "import time\ntime.sleep(120)\n", 1_500);
        let start = std::time::Instant::now();
        assert_eq!(
            generate_model(&g, &input()).unwrap_err(),
            GenerateError::Run(ImportError::TimedOut)
        );
        assert!(start.elapsed() < Duration::from_secs(30));
    }

    #[cfg(windows)]
    #[test]
    fn a_runner_that_writes_nothing_or_garbage_is_a_failed_generation() {
        let Some(python) = system_python() else {
            return;
        };
        let none = scripted(python.clone(), "pass\n", 60_000);
        assert!(matches!(
            generate_model(&none, &input()),
            Err(GenerateError::Run(ImportError::NoOutput { .. }))
        ));
        let garbage = scripted(
            python,
            "open('output.obj', 'w').write('v nan 0 0\\n')\n",
            60_000,
        );
        assert!(matches!(
            generate_model(&garbage, &input()),
            Err(GenerateError::Run(ImportError::Mesh(_)))
        ));
    }
}
