# Craft Anything Web Full Edition — Architecture Audit

Date: 2026-12-29
Repository: `achirbilal27-wq/Craft-Anything-Windows7`
Audited ref: `main` at `6a1588e706f13158b8c3fd17e1915d4a1e4da0f2`

## Goal

Deliver Craft Anything as a real browser application, not a desktop executable and not merely a file-signature viewer. Windows 7 / 8 / 8.1 are host operating systems on which a suitable browser is used. Browser compatibility must be measured against the actual browser engine and required Web APIs.

## Verified current state

- Workspace is Rust edition 2024 and declares `rust-version = 1.97`.
- `apps/craft-anything-web` is a small eframe viewer, not the desktop UI port.
- Its manifest explicitly includes only evidence, formats and analysis workspace crates; the target-specific browser dependencies are eframe, rfd, wasm-bindgen, wasm-bindgen-futures and web-sys.
- `main.rs` documents that the current web version is a viewer and that desktop features (disassembly, JavaScript apps, Android, devices and AI) are absent.
- `viewer.rs` supports choosing/dropping one file, displays triage facts and JSON, and says the file stays in the browser. It does not implement the desktop project's Home/Make/Project/Workbench workflows.
- `triage.rs` runs pure synchronous file triage and caps input at 512 MiB.
- `packaging/web/README.md` says external engines and AI backends require the desktop app. The existing web package is static hosting.
- `xtask/src/main.rs` defines WASM-eligible crates as evidence, formats, disasm, js and analysis. This set is a build gate for browser static analysis, not a declaration that the complete application is browser-ready.
- The desktop UI crate `craft-anything-ui-egui` depends on engine, engines, AI, setup and platform crates; native-only dependencies include file dialogs, clipboard, pollster and system locale.
- The platform crate owns process management, filesystem, terminal capture, program lookup and window capture. These are not direct browser capabilities.
- The engine crate includes project/session/settings/tool registry and uses the platform abstraction. The AI crate contains provider and agent logic, including ureq and OS keyring integrations.
- CI invokes `cargo xtask ci`, including the WASM check; however, a passing WASM check for the declared subset is not equivalent to full web functionality.

## Crate migration classification

| Crate | Browser migration classification | Notes |
|---|---|---|
| evidence | Direct candidate | Evidence types, serialization, hashes; validate wasm build. |
| formats | Direct candidate | Pure parsers; validate memory usage and browser file-size limits. |
| disasm | Direct candidate with performance tests | Pure decoders; WASM compilation is part of xtask's eligible set. |
| js | Direct candidate | Pure Rust JS/Electron analysis; WASM eligible. |
| analysis | Direct candidate with boundary review | Depends on formats/disasm/js; eligible for current static-analysis WASM set. |
| engine | Split/adapt | Session, registry and orchestration can be separated from OS paths, process execution, filesystem and clock assumptions. |
| engines | Backend adapters | Ghidra/ADB/Chromium/Frida/JADX and similar external programs belong in a server/worker, not browser WASM. |
| platform | Backend replacement | Replace native services with explicit browser adapters or remote service APIs; do not compile native process operations into WASM. |
| ai | Backend or browser-safe provider subset | Provider secrets/keyring must not be exposed to browser bundles; use server-side credentials. |
| mcp | Backend service / web transport adaptation | MCP server processes/transport need web-facing HTTP or WebSocket gateway design. |
| setup | Backend or browser permission-scoped subset | Agent installation, backup, rollback and local config writes require host capabilities unavailable to ordinary pages. |
| ui-egui | Port/split required | Existing desktop UI binds deeply to engine/AI/platform and native dialogs; reuse visuals/state concepts but isolate browser-facing UI and async API boundary. |
| testkit | Test-only | Keep out of production web bundle. |
| craft-anything CLI | Backend/host app | CLI and subprocess-based workflow cannot run as a normal browser page. |
| craft-anything desktop app | Not the browser target | Keep as native product; do not substitute it for Web Edition. |
| craft-anything-web | Replace/expand | Current viewer can become the web shell but its screen/workflows need significant expansion. |

## Proposed architecture

1. **Browser frontend:** complete Make, Study, Build, Check, Project, Simple and Advanced/workbench screens, browser-native responsive layout and accessible interaction.
2. **WASM local analysis worker:** evidence, formats, disasm, JavaScript and analysis; use worker-based execution where feasible to avoid blocking rendering. Establish bounded memory/input sizes and cancellation.
3. **Browser persistence adapter:** IndexedDB/OPFS for project metadata and user-approved local files. Provide import/export and clear data controls.
4. **Backend API:** authenticated project/session/job endpoints, AI provider orchestration, external engine execution, build/check jobs, tool execution and MCP gateway.
5. **Capability registry:** every feature reports whether it is browser-local, server-backed, unavailable, or permission-required; UI must never present a stub as a successful operation.
6. **Security:** server-held provider secrets; explicit consent for consequential tool calls; project isolation; input limits; strict origin/CORS policy; audit logging and cancellation.

## Implementation sequence and gates

### Gate 1 — Browser architecture foundation
- Define frontend/backend request and response contracts, error format, job progress and cancellation.
- Introduce browser capability detection and a feature-availability model.
- Add tests for API schemas and feature-state rendering.

### Gate 2 — Full application UI shell
- Implement the main navigation and complete screen skeleton, not just a viewer.
- Maintain consistent state model for projects, active target, jobs, approvals, logs and evidence.
- Build browser-compatible dialogs, file import/export and persistence.

### Gate 3 — Local WASM analysis
- Integrate the eligible crates behind a worker interface.
- Implement binary/JS inspection, evidence views, disassembly, function/control-flow views and hex display where their underlying APIs support it.
- Verify WASM build, memory ceilings, malformed-file handling, cancellation and browser responsiveness.

### Gate 4 — Backend feature restoration
- Implement server-side external engines, AI, agent tools, project build/rebuild and validation.
- Add authorization, consent, job state and progress channels.
- Use an explicit adapter instead of silently replacing unavailable native functions.

### Gate 5 — Legacy browser compatibility
- Test named browser versions on the actual Windows 7/8/8.1 hosts when available.
- Verify WASM, WebGL2, fetch, IndexedDB, file selection, drag/drop, WebSocket and required TLS behavior.
- WebGPU is optional; a WebGL2 fallback must be retained. Do not assume that modern browser versions install or run on every legacy OS.
- Keep graceful capability messages for unsupported APIs.

### Gate 6 — Release verification
- CI: native workspace tests, WASM compile, web package build, browser smoke tests, schema/API tests and security checks.
- Test that each enabled feature performs a real operation, and that disabled capabilities show truthful explanations.
- Publish static frontend and backend separately with versioned API compatibility.

## Important constraints

- A browser-only static site cannot truthfully provide unrestricted local subprocesses, local agent installation, Ghidra/ADB/Frida, or host-level filesystem management.
- Full feature parity therefore requires a backend or an explicitly installed local bridge/agent. A backend is the recommended default for a browser-first edition.
- Compatibility is determined by supported browser APIs and TLS/certificate support, not solely by the Windows version label.
- This audit is based on manifests, source comments and the web packaging guide. It is an architecture classification, not a claim that all classified crates have already been compiled or browser-tested.
