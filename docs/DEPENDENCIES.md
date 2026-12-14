# Dependencies

Every third-party dependency, with license and reason. Allowed licenses are listed in deny.toml.

| Crate | Version | License | Used by | Reason |
| --- | --- | --- | --- | --- |
| proptest | 1.12.0 (default-features off, `std`) | MIT OR Apache-2.0 | archviz-core (dev) | Property tests for invariants (CLAUDE.md). Test-only; transitive: bitflags, cfg-if, chacha20, core_detect, cpufeatures, getrandom, num-traits, rand, rand_core, rand_xorshift, regex-syntax, unarray, all MIT OR Apache-2.0. |
| uuid | 1.29.3 (default-features off, `v5`) | Apache-2.0 OR MIT | archviz-core | UUID type and UUIDv5 derivation (spec D-12). No `v4`, so no RNG. |
| sha1_smol | 1.0.1 | BSD-3-Clause | archviz-core (via uuid) | SHA-1 for UUIDv5; pulled in by the uuid `v5` feature. |
| serde (+ serde_derive) | 1.0.229 (`std`, `derive`) | MIT OR Apache-2.0 | archviz-core | Serialization of the document model (T-104). |
| serde_json | 1.0.157 (`std`) | MIT OR Apache-2.0 | archviz-core | JSON values for the canonical writer and parser; the writer sorts keys itself and rejects non-integers. |
| schemars (+ schemars_derive) | 1.2.3 (`std`, `derive`, `uuid1`) | MIT | archviz-core | Generates schemas/document.schema.json from the model types. |
| insta | 1.49.0 | Apache-2.0 | archviz-core (dev) | Golden-file snapshots (CLAUDE.md). Test-only. |
| jsonschema | 0.63.2 (default-features off) | MIT | archviz-core (dev) | Validates the golden document against the generated schema. Test-only; its transitive crates are MIT, Apache-2.0, BSD, Zlib or Unlicense-or-MIT, checked by cargo deny. |
| uuid (`v4`) | 1.29.3 | Apache-2.0 OR MIT | archviz-cli | Random ids for `new` when the request gives none (Q-49); pulls getrandom 0.4.3 (MIT OR Apache-2.0). Only the CLI enables v4; core never generates random ids. |
| serde, serde_json, schemars | as above | as above | archviz-cli | Request and response types and their schemas in schemas/cli/. |
| insta | 1.49.0 | Apache-2.0 | archviz-cli (dev) | Golden CLI transcripts. |
| archviz-core | (workspace) | GPL-3.0-or-later | archviz-export | The document model and geometry the DXF writer draws. |
| dxf | 0.6.2 | MIT | archviz-export (dev) | Independent DXF reader that checks our writer output in tests (Q-51). Test-only; its 33 transitive crates pass cargo deny. |
| insta, proptest | as above | as above | archviz-export (dev) | DXF golden file and number-format property test. |
| serde_json | 1.0.157 (`std`) | MIT OR Apache-2.0 | archviz-export | Builds the GLB JSON chunk (T-119). |
| gltf | 1.4.1 (default-features off, `names`, `utils`) | MIT OR Apache-2.0 | archviz-export (dev) | Independent glTF reader that checks the GLB writer in tests (Q-56). Test-only; pulls gltf-json and gltf-derive (MIT OR Apache-2.0) and their proc-macro crates, checked by cargo deny. |
| sha2 | 0.10.9 (default-features off) | MIT OR Apache-2.0 | archviz-export | SHA-256 for the Scene Package manifest.sha256 (T-120, Q-58). Pulls digest, block-buffer, crypto-common, generic-array, typenum and cpufeatures (MIT or MIT OR Apache-2.0), checked by cargo deny. |
| serde, schemars | as above | as above | archviz-export | scene.json types and schemas/scene.schema.json (T-120, Q-59). |
| jsonschema | 0.63.2 (default-features off) | MIT | archviz-export (dev) | Validates scene.json against the generated schema. Test-only. |
| archviz-export | (workspace) | GPL-3.0-or-later | archviz-xtask | `cargo xtask golden` writes schemas/scene.schema.json. |
| serde_json | 1.0.157 (`std`) | MIT OR Apache-2.0 | archviz-xtask | Reads CLI responses in the `cargo xtask slice` tests (T-122) and the spike reports of `cargo xtask ue-spike` (T-402). Already in the lock file. |
| interprocess | 2.4.10 (default-features off) | 0BSD OR Apache-2.0 | archviz-cli | The local named pipe the host serves and the CLI attaches through (spec 3.1, T-201). Pulls recvmsg and doctest-file (0BSD, allowed by DEC-12) and windows-sys and widestring (MIT OR Apache-2.0 or similar), checked by cargo deny. |
| getrandom | 0.4.3 (default-features off) | MIT OR Apache-2.0 | archviz-cli | The random pipe name and 256-bit session token in host.json (DEC-13). Already in the lock file through uuid v4. |
| eframe (+ egui, epaint, egui-winit, egui-wgpu, winit, wgpu) | 0.37.0 (default-features off, `wgpu`, `clipboard`), wgpu 30.0.2 | MIT OR Apache-2.0 | archviz-app | The egui app (spec D-14, T-201); wgpu is the renderer D-14 names for the 3D viewer. No `default_fonts`, so epaint_default_fonts (OFL-1.1, Ubuntu-font-1.0) is not built; the app loads a Windows font at run time (DEC-12). The clipboard pulls arboard, clipboard-win and error-code (BSL-1.0, allowed by DEC-12). About 290 transitive crates (winit, wgpu, naga, windows bindings and others), all checked by cargo deny. |
| proptest | as above | as above | archviz-app (dev) | Property tests that every snap and every drag command value lies on the 1/16 in grid (T-202). |
| archviz-cli, archviz-core | (workspace) | GPL-3.0-or-later | archviz-app | The app is a client of the command API (spec C5): it hosts `store::Project` and `host::serve`, and adds no business logic. |
| serde_json, uuid (`v4`) | as above | as above | archviz-app | Collection counts in the project view; random ids for commands the app hosts (Q-49). |
| image | 0.25.10 (default-features off, `png`, `jpeg`) | MIT OR Apache-2.0 | archviz-app | Decodes the PNG or JPEG of the paper plan for an underlay (spec 6.6, T-205, Q-83 (2)(a)); its size is read from the header and checked before decoding. Already in the lock file through egui's clipboard (png); `jpeg` adds zune-jpeg and zune-core (MIT OR Apache-2.0 OR Zlib). |
| sha2 | 0.10.9 (default-features off) | MIT OR Apache-2.0 | archviz-app | The content hash an underlay image is kept under in the project's assets folder (DEC-14). Already used by archviz-export. |
| rfd | 0.18.0 (default-features off) | MIT | archviz-app | The native folder dialog behind the top bar's "Browse…" (T-233, Q-94 (18)). On Windows it pulls only log, raw-window-handle and windows-sys (MIT or MIT OR Apache-2.0), already in the lock file; `cargo deny check` passes. |
| archviz-cli, serde_json | as above | as above | archviz-mcp | The server forwards checked tool calls to the app's host through archviz-cli's host client (T-304, Q-110 3 (a)). No new crate. |
| jsonschema | 0.63.2 (default-features off) | MIT | archviz-mcp, archviz-core (dev) | Validates every tool call's arguments against the tool's JSON Schema in the production server (spec 9.6, T-304). Already in the lock file as a dev dependency of archviz-core; as a normal dependency it brings borrow-or-share 0.2.4 (MIT-0, via referencing and fluent-uri) into the checked graph; MIT-0 is allowed by DEC-29. |
| proptest | as above | as above | archviz-mcp (dev) | Fuzz test that no invalid input reaches the backend (T-304). |
| archviz-mcp, archviz-cli, serde_json | as above | as above | archviz-agent | The built-in agent calls the MCP server's tool table, schema checks and tier gate in process (T-306). No new crate. |
| ureq (+ ureq-proto) | 3.6.0 (default-features off, `native-tls-no-default`) | MIT OR Apache-2.0 | archviz-agent | The HTTPS client for the provider (spec 9.5). Default features are off because they bring webpki-roots (CDLA-Permissive-2.0, not allowed); TLS and root certificates are Windows' own. On Windows adds native-tls, schannel, http, httparse, base64, utf8-zero, rustls-pki-types, der, pem-rfc7468, base64ct and zeroize (MIT or Apache-2.0 families); `cargo deny check` passes. openssl and security-framework are in the lock file for other targets only. |
| log | 0.4 (default-features off, `max_level_debug`, `release_max_level_debug`) | MIT OR Apache-2.0 | archviz-agent | Compiles trace logging out of every build that links the agent: ureq-proto dumps raw request bytes, the API key among them, at trace level (T-306). Already in the lock file. |
| windows-sys | 0.61.2 (`Win32_Foundation`, `Win32_Security_Credentials`) | MIT OR Apache-2.0 | archviz-agent | CredReadW, to read the API key from Windows Credential Manager (spec 9.5). Already in the lock file. |
| archviz-core, archviz-eval | (workspace) | GPL-3.0-or-later | archviz-agent (dev) | The evaluation scenes as test projects. |
| archviz-agent | (workspace) | GPL-3.0-or-later | archviz-app | The chat panel (T-306). |
| Unreal Engine (ProceduralMeshComponent, Json and InputCore modules) | 5.8 | Unreal Engine EULA | ue/ArchVizBridge, ue/ArchVizHost | The runtime target (spec D-15, T-401). Installed separately, not in the Cargo graph, so cargo deny does not see it. Not GPL-compatible: both folders are MIT and share no code with the GPL crates (D-19). |
| Unreal Engine (PythonScriptPlugin) | 5.8 | Unreal Engine EULA | ue/ArchVizBridge/Scripts | Developer tooling only: the editor script that creates the master material (T-404, spec 12.2). Enabled on its command line, not by the plugin or the host, so the packaged build does not hold it. |
| Unreal Engine (GeometryProcessing) | 5.8 | Unreal Engine EULA | ue/ArchVizBridge | The constrained Delaunay triangulation of collision outlines (T-402). Installed with the engine. |
| Inno Setup | 6.7.3 | Inno Setup License (free, commercial use allowed) | xtask (`cargo xtask package`) | Builds the per-user Windows installer of the app and the packaged viewer (spec D-15, T-407, Q-128 1). A build tool only, installed with `winget install JRSoftware.InnoSetup` and found through `ARCHVIZ_ISCC` or its default folder. Not in the Cargo graph, so `cargo deny` does not see it; the installer it writes carries only its small setup stub. |
