# Lumora

A headless 3D modeling engine for AI agents, written in pure Rust. Agents describe a part in a
short pipe language; Lumora builds a watertight solid, checks it, and reports back in about a
hundred tokens.

> **Lumora is a fork of [Forma](https://github.com/wrong-nebula/forma)** by wrong-nebula and
> contributors, forked at `v0.4.2`. The modeling kernel and language are their work. This fork
> renames the project, fixes a set of defects and adds tests. See [`NOTICE.md`](NOTICE.md) for
> attribution and [`CHANGELOG.md`](CHANGELOG.md) for what changed.

<p align="center">
  <img src="examples/previews/bolt.png" alt="Four-view preview of a threaded hex bolt, rendered by Lumora" width="420" />
</p>

```lumora
head = cyl(0.7, 0.4, segs=6, z0=0)
shank = thread(0.32, 0.42, 0.16, 6) | align_z0(0.38)
bolt = head | add(shank)
  | mat("titanium", color=(0.74, 0.78, 0.84), metallic=0.92, roughness=0.22)
```

```text
OK [45.34ms] parts=3
- bolt: V=1354 F=2704 WT=ok NM=0 B=0 g=0 vol=0.896 bbox=[-0.70,-0.61,0.00]..[0.70,0.61,1.34] size=[1.40,1.21,1.34]
```

## What it does

- **Pipe language.** `box | bevel | shell | cut`, with selectors such as `vertical`, `top_rim`
  and `sides` instead of vertex indices. A second, more compact line dialect is also included.
- **Solid modeling kernel.** Double-precision polyhedral meshes, BVH-accelerated booleans with
  batching for hole patterns, bevel, shell, solidify, Catmull-Clark subdivision, loft, sweep,
  helical thread, 3D text, linear and radial patterns, deformers, voxel remesh, decimation.
- **Checks on every step.** Each result is tested for watertightness, winding, non-manifold
  edges and volume. In strict mode a script that produces an invalid solid is rolled back.
- **Spatial queries.** `clearance(a, b)` for the minimum distance between parts, `section(p, z)`
  for cross-section loops and area, Euler genus for counting through-holes.
- **Rendering without a GPU.** A software renderer writes a four-view PNG; `draw` writes a
  dimensioned SVG blueprint.
- **Import and export.** Reads `.glb`, `.obj`, `.stl`. Writes `.glb` (PBR materials and UVs),
  faceted `.step`, `.3mf`, `.stl`, `.obj`, `.svg`, `.png`, and `.blend` through an optional
  Blender bridge.
- **Four ways in.** Native CLI, MCP server, JavaScript library on WebAssembly, HTTP server.

## Install

### Build from source

Requires a stable Rust toolchain.

```bash
git clone https://github.com/rgdexciv/lumora.git
cd lumora
cargo build --release
./target/release/lumora eval --strict --out bolt.glb --render bolt.png examples/bolt.lumora
```

This builds `lumora` (CLI) and `lumora-mcp` (MCP server). The HTTP server is opt-in:
`cargo build --release -p lumora-server`.

### Run the WebAssembly build with Node

The repository is also an npm package with a prebuilt `wasm/lumora.wasm`, so Node 18 or later
can run it without Rust. It is not published to the npm registry; install it from GitHub:

```bash
npx -y github:rgdexciv/lumora eval --strict --out bolt.glb examples/bolt.lumora
```

## Use

### CLI

```bash
lumora spec                                        # language reference, about 355 tokens
lumora eval --strict --out part.glb script.lumora  # build, verify, export
lumora render --out preview.png script.lumora      # four-view PNG
lumora draw --out blueprint.svg script.lumora      # dimensioned SVG blueprint
```

Scripts are read from a file or from stdin. Exit status is `0` on success, `1` on a script
error, `2` on a usage error and `3` when strict mode rejects the result.

### MCP server

Four tools: `eval`, `inspect`, `tx` (checkpoint, rollback, undo, reset) and `export`.

```json
{
  "mcpServers": {
    "lumora": {
      "command": "npx",
      "args": ["-y", "-p", "github:rgdexciv/lumora", "lumora-mcp"]
    }
  }
}
```

To use the native binary instead, set `"command"` to the path of `target/release/lumora-mcp`
and drop `"args"`.

### JavaScript

```js
import { evalPipe, exportMesh, renderPng } from "lumora-3d";

const code = `flange = box(4, 2, 0.4) | cut(cyl(0.5, 1))`;
const obs = await evalPipe(code, { strict: true });   // { ok, text, parts, ... }
const glb = await exportMesh(code, "glb");            // Uint8Array
const png = await renderPng(code, 512);               // Uint8Array
```

### HTTP server

```bash
LUMORA_BIND=127.0.0.1:8080 lumora-server
curl -s localhost:8080/v1/eval -d '{"code":"p = box(1,1,1)","format":"glb"}' -o p.glb
```

Endpoints: `GET /health`, `GET /spec`, `POST /v1/eval`, `POST /v1/process`. Scripts run with
filesystem import disabled; assets are passed in the request as base64.

### For agents

- [`SKILL.md`](SKILL.md): agent skill with workflow, syntax and verified recipes
- [`AGENTS.md`](AGENTS.md): integration guide
- [`llms.txt`](llms.txt): machine-readable index
- [`grammar/lumora_pipe.gbnf`](grammar/lumora_pipe.gbnf): grammar for constrained decoding
  (`lumora spec --gbnf`)

## Repository layout

| Path | Contents |
|---|---|
| `crates/lumora-core` | Mesh kernel, booleans, modeling ops, importers, exporters, renderer |
| `crates/lumora-lang` | The two script dialects and the transactional evaluator |
| `crates/lumora-cli` | `lumora` binary |
| `crates/lumora-mcp` | `lumora-mcp` stdio MCP server |
| `crates/lumora-server` | `lumora-server` HTTP service (opt-in) |
| `crates/lumora-wasm` | C-ABI bridge compiled to `wasm/lumora.wasm` |
| `bin/`, `lib/`, `wasm/` | npm package: CLI and MCP entry points, JS API, prebuilt WASM |
| `examples/` | Runnable scripts and their rendered previews |
| `grammar/` | GBNF grammar for the pipe language |
| `tests/` | End-to-end smoke test for the npm package |
| `bench/`, `notebooks/` | Upstream benchmark harness, recorded results and reference meshes |
| `docs/upstream-research/` | Upstream research and verification reports, unmodified |

## Development

```bash
cargo test --workspace          # unit, kernel, regression and fuzz tests
cargo clippy --workspace --all-targets
npm run build:wasm              # rebuild wasm/lumora.wasm (needs the wasm32-unknown-unknown target)
npm test                        # end-to-end test of the JS API, CLI and MCP server
```

The fuzz tests take a few minutes in an unoptimized build; `cargo test --release` is faster.

## Benchmarks

The upstream project measured Forma `v0.4.2` against headless Blender across twelve language
models. Those reports are kept, unmodified and under their original name, in
[`docs/upstream-research/`](docs/upstream-research/), with the raw results in
[`bench/results/`](bench/results/). They describe the engine this fork started from. They have
not been re-run against Lumora, so this README does not restate their numbers as its own.

## License

GNU General Public License v3.0 or later (`GPL-3.0-or-later`). See [`LICENSE`](LICENSE) and
[`NOTICE.md`](NOTICE.md).
