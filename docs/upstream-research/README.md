# Upstream research reports

These reports were written by the authors of [Forma](https://github.com/wrong-nebula/forma),
the project Lumora is forked from. They describe Forma up to `v0.4.2` and are kept here
unmodified, including the original project name, file paths and command names.

They have not been re-run against Lumora. Treat every figure in them as a measurement of
upstream Forma.

| Report | Subject |
|---|---|
| [`PHASE1_ARCHITECTURE_AUDIT.md`](PHASE1_ARCHITECTURE_AUDIT.md) | Audit of headless Blender as an agent target |
| [`PHASE1_BASELINE_REPORT.md`](PHASE1_BASELINE_REPORT.md) | Baseline results for the Blender `bpy` workflow |
| [`PHASE2_LANGUAGE_ABLATION.md`](PHASE2_LANGUAGE_ABLATION.md) | Comparison of the pipe and compact dialects |
| [`EXTENDED_BENCHMARK_REPORT.md`](EXTENDED_BENCHMARK_REPORT.md) | Twelve-model benchmark study |
| [`VERIFICATION_REPORT.md`](VERIFICATION_REPORT.md) | Geometry, slicer, Blender import, fuzz and MCP verification |
| [`AUTORESEARCH_HILLCLIMB.md`](AUTORESEARCH_HILLCLIMB.md) | Automated performance hill-climbing runs |

To map a command in these reports onto this fork, replace `forma` with `lumora`
(`forma eval` becomes `lumora eval`, `crates/forma-core` becomes `crates/lumora-core`).
