# Changelog

## 0.5.0 — 2026-12-03

First release of Lumora, forked from [Forma](https://github.com/wrong-nebula/forma) `v0.4.2`.
See [`NOTICE.md`](NOTICE.md) for attribution.

### Renamed (breaking)

| Was | Now |
|---|---|
| crates `forma-{core,lang,cli,mcp,server,wasm}` | `lumora-{core,lang,cli,mcp,server,wasm}` |
| binaries `forma`, `forma-mcp`, `forma-server` | `lumora`, `lumora-mcp`, `lumora-server` |
| npm package `forma-3d` | `lumora-3d` (not published to the npm registry) |
| `Forma-Pipe`, `Forma-DSL` | `Lumora-Pipe`, `Lumora-DSL` |
| `FORMA_BIND`, `FORMA_WORKERS` | `LUMORA_BIND`, `LUMORA_WORKERS` |
| response headers `X-Forma-*` | `X-Lumora-*` |
| WebAssembly exports `forma_*` | `lumora_*` |
| JS API `loadForma`, `FormaSession` | `loadLumora`, `LumoraSession` |
| glTF flag `asset.extras.forma_yup` | `asset.extras.lumora_yup` (the old flag is still read) |

### Fixed

**Script evaluation**

- A failed script could leave the scene modified. `eval_script` rolled back by popping one
  undo entry, so a script that called `undo()` or `rollback()` before failing shifted the
  stack: the failure then discarded work from an *earlier* successful eval, or kept
  half-applied parts. Failed evals now restore parts, undo history, checkpoints and the
  default export part exactly.
- Numeric literals that overflow to infinity (`1e999`) were accepted and reached vertex
  coordinates. Both dialects now reject non-finite numbers, including `inf`, `nan` and `1/0`
  in the compact dialect. `deg()` reports overflow like the other math helpers.

**Importers**

- GLB: accessor `count`, `byteOffset` and `byteStride` were combined with unchecked
  arithmetic. Crafted values overflowed, which panicked (or passed the bounds check and then
  failed an allocation). They now produce an ordinary error.
- GLB: a node graph with shared children or cycles was explored along every path, bounded
  only by depth 64, so a two-node file could take effectively forever. Each node is now
  visited once.
- GLB: `POSITION` accessors that are not float32 were decoded as float32 garbage. They are
  now rejected with a clear message.
- GLB: chunk-length check could overflow on 32-bit targets (WebAssembly).
- OBJ: a face index of `isize::MIN` overflowed on negation.

**HTTP server**

- `LUMORA_WORKERS=0` started zero workers, so every request was answered `503`. The value
  is now clamped to 1..=64, the same as `--workers`.
- Request-line and header lines were read without a length limit, so a client that never
  sent a newline could grow memory indefinitely. Lines are capped at 8 KB (`414` / `431`),
  and the 64-header cap now counts lines rather than distinct names.
- `Expect: 100-continue` was ignored, so curl waited about a second before sending any body
  larger than 1 KB. The server now sends the interim response.
- Routes with a query string (`/health?x=1`) returned `404`, and `/spec` matched any path
  with that prefix. Routing now uses the path only.
- A non-numeric `Content-Length` was treated as 0. It is now a `400`.

**CLIs and MCP servers**

- `render` and `draw` without `--out` did nothing and exited 0. They now exit 2 with a message.
- Unknown options were treated as input file names. They are now reported as unknown options.
- npm CLI: a flag missing its value was silently ignored, and an unknown `--dialect` fell back
  to `pipe`. Both are now usage errors.
- npm MCP server: a line containing valid JSON that is not an object (for example `null`)
  crashed the process. Both MCP servers now answer `-32600 Invalid Request`.

**Build and tests**

- `cargo clippy` failed on the workspace: seven WebAssembly exports dereference raw pointers
  without being marked `unsafe`. They are now `unsafe extern "C"` with safety documentation.
- The PNG renderer test asserted a 50 ms wall-clock budget in unoptimized builds and failed
  on ordinary hardware. The budget now applies to optimized builds only.
- The npm smoke test extracted recipes with a regex that never matched CRLF line endings, so
  it failed on Windows checkouts.
- The version number was hard-coded in nine places. Rust reads it from Cargo and the npm
  entry points read it from `package.json`.

### Added

- `examples/` with four runnable scripts and engine-rendered previews, covered by a test.
- 19 regression tests (core importers, script front-end, HTTP server).
- `Scene::begin_tx` / `Scene::abort_tx` for exact transactional rollback.
- `.github/workflows/ci.yml`: tests, clippy, WebAssembly build and npm smoke test.

### Removed

- Upstream launch artwork, launch video script, showcase page and their generator script.

### Changed

- The npm publish workflow is manual-only (`workflow_dispatch`), so creating a GitHub
  release does not attempt to publish a package.
