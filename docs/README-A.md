# AIArchViz

A parametric floor plan to Unreal Engine 5 visualization system. A user states
dimensions from a paper plan. A deterministic solver places every wall, opening and
piece of equipment. The same document exports to a DXF plan, a glTF model, an IFC
file and a Scene Package that a packaged Unreal Engine viewer loads.

Priorities, in order: precision, predictability, ease of use, realism.

- Specification: [docs/SPEC.md](SPEC.md). Plan: [docs/PLAN.md](PLAN.md).
- Rules for contributors and for Claude Code sessions: [CLAUDE.md](../CLAUDE.md).
- Using the app (not a developer guide): [docs/USER-GUIDE.md](USER-GUIDE.md).

## The ideas you need before reading code

- **Lengths are integers.** A length is `i64` nanometers inside a `Length` type. There is
  no `f32` or `f64` in `crates/core`, and none is allowed there. Every length a person
  sees is shown in feet, inches and fractions at 1/16 in; a value that is off that grid
  has a leading `~`.
- **The agent never computes a coordinate.** Every displacement comes from deterministic
  code (spec P2). An agent proposes an edit with named references ("4 in toward the east
  along W-007"); the solver turns it into numbers.
- **Same input, byte-identical output.** Maps are `BTreeMap`, output is sorted before it
  is serialized, and nothing depends on hash order, a clock or randomness.
- **Everything goes through commands.** A command changes the document, the log records
  it, and undo restores the document byte for byte. A proposal is checked, echoed in
  plain language and committed only when the user confirms it in the app.
- **The Scene Package is the only contract** between the Rust workspace and the Unreal
  project. `crates/` and `ue/ArchVizBridge` share no code.

## Layout

| Path | What it is |
| --- | --- |
| `crates/core` | The document model, solver, commands, validation and pure export logic. No I/O, no clock, no randomness, builds for wasm32. |
| `crates/export` | Writers for DXF, glTF (GLB), IFC4 and the Scene Package. |
| `crates/cli` | The `archviz` binary: JSON in, JSON out, one command per call. |
| `crates/mcp` | `archviz-mcp`, an MCP server over stdio that forwards calls to the app ([docs/MCP.md](MCP.md)). |
| `crates/agent` | The agent loop and provider adapters. |
| `crates/app` | The egui app and its wgpu viewer. |
| `crates/converters` | Sandboxed runners for the external tools (FreeCAD, Blender, mesh and material generators). |
| `crates/eval` | The agent evaluation harness and its case files. |
| `crates/timing` | The release timing tests of `cargo xtask check` (outside core, which has no clock). |
| `xtask` | The `cargo xtask` commands below. |
| `ue/ArchVizBridge` | The Unreal Engine plugin (MIT licensed) that reads a Scene Package. |
| `ue/ArchVizHost` | The Unreal project that packages the viewer. |
| `fixtures`, `schemas` | Conformance fixtures and the generated JSON schemas. Never edit them by hand; `cargo xtask golden` writes them. |
| `docs` | Spec, plan, progress, decisions, questions and dependencies. |

## Set up

Windows 11 x64. Install Git, Visual Studio Build Tools with the C++ workload, and
[rustup](https://rustup.rs). `rust-toolchain.toml` pins the Rust version and its targets
(`x86_64-pc-windows-msvc`, `wasm32-unknown-unknown`), so the first `cargo` call installs
them. Then install the two cargo tools the check needs, at the versions CI pins in
`.github/workflows/ci.yml`:

```powershell
cargo install cargo-deny --version 0.22.1 --locked
```

```powershell
cargo install cargo-nextest --version 0.9.154 --locked
```

Unreal Engine 5.8 (from the Epic launcher) is needed only to build the viewer. Set
`ARCHVIZ_UE_DIR` if it is not in the default Epic Games folder. FreeCAD and Blender are
needed only for STEP and mesh import; their pinned versions are in `tools.toml`, and
the converters report what they cannot find.

A first build of the workspace takes about 15 minutes. Do not set `CARGO_TARGET_DIR`,
and do not run `cargo clean`; both bring that cost back.

## Everyday commands

```powershell
cargo run -p archviz-app --release
```

Opens the app.

```powershell
cargo test -p archviz-core
```

Tests one crate. While iterating, work on the crate you touch: `cargo fmt --all`,
`cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo test -p <crate>`.

```powershell
cargo xtask check
```

The full check, and what CI runs. It takes 10 to 13 minutes. In order: float lint on
`crates/core`, `fmt`, `cargo deny`, `clippy` with warnings denied, tests under
`cargo nextest`, one release test build, the release timing tests, the release overflow
check, and a wasm32 build of core. Run it in the background and let it finish.

The timing step runs four release tests on a 500-element project (250 walls, 125
windows and 125 pieces of equipment, with 1,500 constraints): a solve under 50 ms, an
export to all four formats, the same export with the 125 openings styled as doors and
slider windows, and a load from canonical JSON. Their limits are `LIMIT_MICROS`,
`EXPORT_LIMIT_MICROS` and `LOAD_LIMIT_MICROS` in `crates/timing/src/lib.rs`, recorded in
[docs/DECISIONS.md](DECISIONS.md) (DEC-56, DEC-230). To see only the numbers:

```powershell
cargo test --release -p archviz-timing -p archviz-core --lib --locked -- --nocapture 500_
```

The pictures of [docs/USER-GUIDE.md](USER-GUIDE.md) are drawn off screen from the sample
shop. After a visible change, draw them again, look at each one and copy them from
`target/screenshots-T-508` to `docs/user-guide`:

```powershell
cargo test -p archviz-app guide_pictures -- --ignored
```

## Commands

| Command | What it does |
| --- | --- |
| `cargo xtask golden` | Regenerates `schemas/`, `fixtures/*/commands.txt` and the insta snapshots. Review every diff by hand before committing. |
| `cargo xtask slice` | Replays the shop and L-room fixtures and writes their DXF, GLB and Scene Package to `target/slice` ([docs/SLICE.md](SLICE.md)). |
| `cargo xtask ue-build` | Packages `ue/ArchVizHost` for Win64 into `target/ue`. Give it a long background limit; an orphaned cook locks DLLs. |
| `cargo xtask ue-spike` | Runs the packaged build on the 500-element packages and prints the load table. |
| `cargo xtask package [--verify]` | Builds the per-user Windows installer; `--verify` installs and uninstalls it in a temp folder and fails on residue. Needs Inno Setup 6 (`ARCHVIZ_ISCC` if it is elsewhere). |

## Running the pieces

The command line takes a command and a project folder, and reads JSON from standard input
(the schemas are in `schemas/`):

```powershell
cargo build -p archviz-cli --release
```

The packaged viewer shows nothing unless it is told which Scene Package to load:

```powershell
target\ue\Windows\ArchVizHost.exe -ArchVizPackage="C:\path\to\Shop-scene"
```

The MCP server for Claude Code and other agents is described in [docs/MCP.md](MCP.md). The
built-in assistant reads its OpenAI key from Windows Credential Manager (generic credential,
address `https://api.openai.com/v1`, user name `AIArchViz`); never put a key in a file.

## Rules that the check enforces

- No floats in `crates/core` (float lint), no `unsafe`, no panics on bad input: return a
  `Result`.
- No doc tests. Never write runnable examples in `///` or `//!` comments; put the
  example in a `#[test]`. A new library crate sets `doctest = false` under `[lib]`.
- A new dependency goes in [docs/DEPENDENCIES.md](DEPENDENCIES.md) with its
  license and reason, and `cargo deny check` must pass.
- Unit tests sit beside the code, `proptest` covers invariants and `insta` covers
  golden files.
- Source files stay under about 500 lines, tests included. It is a heuristic: prefer a
  new module over growing a large file.

## How work is done here

One task per session. Read the task in [docs/PLAN.md](PLAN.md) and the spec
sections it cites, write failing tests first, implement, run `cargo xtask check`, then
commit as `T-xxx: title`, add one line to [docs/PROGRESS.md](PROGRESS.md) and push.
A spec question goes to [docs/QUESTIONS.md](QUESTIONS.md) with options and a
recommendation, and the owner answers it. `docs/SPEC.md` is never edited by a session;
a deviation is an entry in [docs/DECISIONS.md](DECISIONS.md) that the owner approves.

## Licenses

GPL-3.0-or-later at the root ([LICENSE](../LICENSE)); MIT inside `ue/ArchVizBridge`.
