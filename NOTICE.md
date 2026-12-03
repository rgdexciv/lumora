# Notice

Lumora is a fork of **Forma** (<https://github.com/wrong-nebula/forma>), forked from
upstream release `v0.4.2` (commit `2d6fa78`).

The modeling kernel, the two script dialects, the CLI, the MCP server, the HTTP server,
the WebAssembly bridge and the benchmark harness were written by the Forma authors.
Their commits are preserved unmodified in this repository's history.

## Upstream authors

As recorded in the upstream commit history:

- wrong-nebula (project author)
- Gregory Luneau
- Dead Internet
- Alex9001
- Lutz Paelike
- Nebula

## License

Forma is licensed under the GNU General Public License, version 3 or (at your option)
any later version. Lumora is a modified version of Forma and is distributed under the
same terms. The full license text is in [`LICENSE`](LICENSE).

Copyright in the original work remains with the Forma authors. Copyright in the
modifications listed below belongs to their author (rgdexciv).

## Modifications

This is a modified version of Forma. Changes were first made on 2026-12-03.

- Renamed the project, crates, binaries, npm package, script language names, environment
  variables, HTTP headers and WebAssembly exports from `forma` to `lumora`.
- Fixed the defects listed in [`CHANGELOG.md`](CHANGELOG.md) and added regression tests.
- Removed upstream launch and marketing material (hero artwork, launch video script,
  showcase page and their generator), which describes the Forma brand rather than this fork.
- Moved the upstream research reports to [`docs/upstream-research/`](docs/upstream-research/)
  and left them, the recorded benchmark results in `bench/results/` and the reference
  meshes in `bench/ref_meshes/` exactly as upstream published them.
- Added example scripts, a continuous-integration workflow and this notice.

Files exported by upstream Forma remain importable: the legacy `asset.extras.forma_yup`
glTF flag and the `forma-core 0.2` / `forma-core 0.4` generator strings are still recognised.
