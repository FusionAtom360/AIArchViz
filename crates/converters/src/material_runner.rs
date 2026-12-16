//! The local material generator: StableMaterials (DEC-52), run by a fixed
//! script in its own Python, with one photo or prompt and one seed in a fresh
//! work directory, offline, under the job-object limits of T-503.
//!
//! The model folder holds Python code (`pipeline.py`) that the script runs, so
//! its hash is checked before every run. The weights are safetensors.

use std::collections::BTreeMap;
use std::path::PathBuf;

use archviz_core::{ContentHash, MapKind};

use crate::convert::{ImportError, WorkDir, detail, tool_env};
use crate::generator::{GeneratorId, Locality, sha256_content_hash};
use crate::material_gen::{MaterialGenerateError, MaterialGenerator, MaterialSource, file_stem};
use crate::sandbox::{IsolationPolicy, Limits, Outcome, RunReport, RunSpec, run_confined};

const SCRIPT: &str = include_str!("../scripts/gen_material.py");
const SCRIPT_NAME: &str = "gen_material.py";

/// The `pipeline.py` of StableMaterials revision 4d452731 (DEC-52).
const PIPELINE_SHA256: &str =
    "sha256:0e0a5cd721d4abadd2ceb2e46fc3ee876b93e720fb63caf8bb74784ede5a55be";

/// The largest map read back from the script, in bytes.
const MAX_MAP_BYTES: u64 = 64 * 1024 * 1024;

/// The maps StableMaterials makes.
const MAPS: [MapKind; 5] = [
    MapKind::BaseColor,
    MapKind::Normal,
    MapKind::Height,
    MapKind::Roughness,
    MapKind::Metallic,
];

/// Where the generator's runtime and model are, and how a run is limited.
#[derive(Debug, Clone)]
pub struct LocalMaterialConfig {
    /// The Python of the generator's own environment.
    pub python: PathBuf,
    /// The text `python --version` must contain.
    pub python_version: String,
    /// The downloaded model repository.
    pub model_dir: PathBuf,
    /// The hash `model_dir/pipeline.py` must have.
    pub pipeline_sha256: ContentHash,
    pub id: GeneratorId,
    pub limits: Limits,
    pub policy: IsolationPolicy,
    pub scratch_root: PathBuf,
}

impl LocalMaterialConfig {
    /// The chosen model at its pinned revision, with limits sized for a GPU
    /// run: ten minutes and 24 GiB.
    pub fn new(python: PathBuf, model_dir: PathBuf) -> LocalMaterialConfig {
        LocalMaterialConfig {
            python,
            python_version: "Python 3.11".into(),
            model_dir,
            pipeline_sha256: ContentHash::parse(PIPELINE_SHA256).unwrap_or_else(|| unreachable!()),
            id: GeneratorId {
                model: "StableMaterials".into(),
                version: "4d452731".into(),
            },
            limits: Limits {
                wall_time: std::time::Duration::from_secs(600),
                memory_bytes: 24 * 1024 * 1024 * 1024,
                max_processes: 8,
            },
            // The GPU, the model folder and the Python environment sit outside
            // what an AppContainer can read (as in DEC-48).
            policy: IsolationPolicy::JobOnly,
            scratch_root: std::env::temp_dir(),
        }
    }

    /// From `ARCHVIZ_MATERIAL_PYTHON` and `ARCHVIZ_MATERIAL_MODEL_DIR`, or
    /// None when either is unset.
    pub fn from_env() -> Option<LocalMaterialConfig> {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
        Some(LocalMaterialConfig::new(
            var("ARCHVIZ_MATERIAL_PYTHON")?,
            var("ARCHVIZ_MATERIAL_MODEL_DIR")?,
        ))
    }
}

/// The runner of the fixed script.
#[derive(Debug, Clone)]
pub struct LocalMaterialGenerator {
    config: LocalMaterialConfig,
    script: &'static str,
}

impl LocalMaterialGenerator {
    pub fn new(config: LocalMaterialConfig) -> LocalMaterialGenerator {
        LocalMaterialGenerator {
            config,
            script: SCRIPT,
        }
    }

    /// A runner of a script of the caller's (tests only).
    #[cfg(test)]
    fn with_script(config: LocalMaterialConfig, script: &'static str) -> LocalMaterialGenerator {
        LocalMaterialGenerator { config, script }
    }

    fn run(
        &self,
        source: &MaterialSource,
        seed: u64,
    ) -> Result<BTreeMap<MapKind, Vec<u8>>, ImportError> {
        let c = &self.config;
        if !c.python.exists() {
            return Err(ImportError::ToolMissing(c.python.display().to_string()));
        }
        let work = WorkDir::create(&c.scratch_root)?;
        let run = |args: &[&str]| -> Result<RunReport, ImportError> {
            let mut env = tool_env(&c.python, &work.0);
            env.push((
                "ARCHVIZ_MODEL_DIR".into(),
                c.model_dir.display().to_string(),
            ));
            for offline in ["HF_HUB_OFFLINE", "TRANSFORMERS_OFFLINE"] {
                env.push((offline.into(), "1".into()));
            }
            let report = run_confined(&RunSpec {
                program: c.python.clone(),
                args: args.iter().map(|a| (*a).to_string()).collect(),
                work_dir: work.0.clone(),
                env,
                limits: c.limits.clone(),
                policy: c.policy,
            })
            .map_err(ImportError::Sandbox)?;
            match report.outcome {
                Outcome::TimedOut => Err(ImportError::TimedOut),
                Outcome::Exited(0) => Ok(report),
                Outcome::Exited(exit_code) => Err(ImportError::ToolFailed {
                    exit_code,
                    detail: detail(&report),
                }),
            }
        };

        let version = run(&["--version"])?;
        if !version.stdout.contains(&c.python_version) {
            return Err(ImportError::WrongVersion {
                expected: c.python_version.clone(),
                found: version.stdout.trim().to_string(),
            });
        }
        let pipeline = c.model_dir.join("pipeline.py");
        let code = std::fs::read(&pipeline)
            .map_err(|_| ImportError::ToolMissing(pipeline.display().to_string()))?;
        let found = sha256_content_hash(&code);
        if found != c.pipeline_sha256 {
            return Err(ImportError::WrongVersion {
                expected: c.pipeline_sha256.as_str().to_string(),
                found: found.as_str().to_string(),
            });
        }

        let write = |name: &str, bytes: &[u8]| {
            std::fs::write(work.0.join(name), bytes)
                .map_err(|e| ImportError::Io(format!("{name}: {e}")))
        };
        write(SCRIPT_NAME, self.script.as_bytes())?;
        write("seed.txt", seed.to_string().as_bytes())?;
        match source {
            MaterialSource::Photo(png) => write("input.png", png)?,
            MaterialSource::Prompt(text) => write("prompt.txt", text.as_bytes())?,
        }
        run(&["-I", SCRIPT_NAME])?;

        let mut maps = BTreeMap::new();
        for kind in MAPS {
            let name = format!("{}.png", file_stem(kind));
            let path = work.0.join(&name);
            // A missing map is left out; the caller counts them.
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if meta.len() > MAX_MAP_BYTES {
                return Err(ImportError::InputTooLarge);
            }
            let bytes =
                std::fs::read(&path).map_err(|e| ImportError::Io(format!("{name}: {e}")))?;
            maps.insert(kind, bytes);
        }
        Ok(maps)
    }
}

impl MaterialGenerator for LocalMaterialGenerator {
    fn id(&self) -> GeneratorId {
        self.config.id.clone()
    }

    fn locality(&self) -> Locality {
        Locality::Local
    }

    fn generate(
        &self,
        source: &MaterialSource,
        seed: u64,
    ) -> Result<BTreeMap<MapKind, Vec<u8>>, MaterialGenerateError> {
        let maps = self.run(source, seed).map_err(MaterialGenerateError::Run)?;
        if maps.len() != MAPS.len() {
            return Err(MaterialGenerateError::NoOutput {
                detail: format!("{} of {} maps", maps.len(), MAPS.len()),
            });
        }
        Ok(maps)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::time::Duration;

    use super::*;

    /// A system Python, standing in for the generator's runtime, or None.
    fn system_python() -> Option<PathBuf> {
        let path = std::env::var_os("PATH")?;
        let found = std::env::split_paths(&path)
            .map(|d| d.join("python.exe"))
            .find(|p| p.exists() && !p.to_string_lossy().contains("WindowsApps"));
        if found.is_none() {
            eprintln!("SKIPPED: no python.exe on PATH for the material runner tests");
        }
        found
    }

    /// A model folder holding the `pipeline.py` the config pins.
    fn model(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("archviz-matrun-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pipeline.py"), "# pinned\n").unwrap();
        dir
    }

    /// A runner of a test script (never user input) under the job object.
    fn scripted(
        python: PathBuf,
        name: &str,
        script: &'static str,
        wall_ms: u64,
    ) -> LocalMaterialGenerator {
        let mut config = LocalMaterialConfig::new(python, model(name));
        config.pipeline_sha256 = crate::sha256_content_hash(b"# pinned\n");
        config.python_version = "Python 3".into();
        config.policy = IsolationPolicy::JobOnly;
        config.limits.wall_time = Duration::from_millis(wall_ms);
        config.limits.memory_bytes = 2 * 1024 * 1024 * 1024;
        LocalMaterialGenerator::with_script(config, script)
    }

    /// Writes each map as the text of what the script was given.
    const ECHO: &str = "import os\n\
        seed = open('seed.txt').read()\n\
        given = open('prompt.txt').read() if os.path.exists('prompt.txt') \
        else str(len(open('input.png', 'rb').read()))\n\
        for name in ('basecolor', 'normal', 'height', 'roughness', 'metallic'):\n\
        \x20   open(name + '.png', 'w').write(name + ' ' + seed + ' ' + given)\n";

    fn prompt() -> MaterialSource {
        MaterialSource::Prompt("red brick".into())
    }

    #[test]
    fn the_runner_hands_the_script_its_input_and_reads_five_maps() {
        let Some(python) = system_python() else {
            return;
        };
        let g = scripted(python, "echo", ECHO, 60_000);
        let maps = g.generate(&prompt(), 7).unwrap();
        assert_eq!(maps.len(), 5);
        assert_eq!(maps[&MapKind::Normal], b"normal 7 red brick");
        let maps = g.generate(&MaterialSource::Photo(vec![0; 40]), 8).unwrap();
        assert_eq!(maps[&MapKind::Metallic], b"metallic 8 40");
    }

    #[test]
    fn a_missing_python_is_reported() {
        let dir = model("missing");
        let config = LocalMaterialConfig::new(dir.join("no-such-python.exe"), dir);
        assert!(matches!(
            LocalMaterialGenerator::new(config).generate(&prompt(), 1),
            Err(MaterialGenerateError::Run(ImportError::ToolMissing(_)))
        ));
    }

    #[test]
    fn a_changed_pipeline_file_is_not_run() {
        let Some(python) = system_python() else {
            return;
        };
        let g = scripted(python, "changed", ECHO, 60_000);
        std::fs::write(g.config.model_dir.join("pipeline.py"), "import os\n").unwrap();
        assert!(matches!(
            g.generate(&prompt(), 1),
            Err(MaterialGenerateError::Run(ImportError::WrongVersion { .. }))
        ));
    }

    #[test]
    fn a_crash_a_hang_and_a_missing_map_are_failed_generations() {
        let Some(python) = system_python() else {
            return;
        };
        let crash = scripted(python.clone(), "crash", "import sys\nsys.exit(3)\n", 60_000);
        assert!(matches!(
            crash.generate(&prompt(), 1),
            Err(MaterialGenerateError::Run(ImportError::ToolFailed {
                exit_code: 3,
                ..
            }))
        ));
        let hang = scripted(
            python.clone(),
            "hang",
            "import time\ntime.sleep(120)\n",
            1_500,
        );
        let start = std::time::Instant::now();
        assert_eq!(
            hang.generate(&prompt(), 1).unwrap_err(),
            MaterialGenerateError::Run(ImportError::TimedOut)
        );
        assert!(start.elapsed() < Duration::from_secs(30));
        let short = scripted(
            python,
            "short",
            "open('basecolor.png', 'w').write('x')\n",
            60_000,
        );
        assert!(matches!(
            short.generate(&prompt(), 1),
            Err(MaterialGenerateError::NoOutput { .. })
        ));
    }
}
