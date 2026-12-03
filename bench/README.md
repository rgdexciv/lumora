# Benchmark harness

This directory is the benchmark and verification harness from upstream
[Forma](https://github.com/wrong-nebula/forma). See [`NOTICE.md`](../NOTICE.md).

| Path | Contents |
|---|---|
| `tasks.py` | Task definitions with exact target dimensions |
| `eval_*.py` | Model evaluation runs (baseline `bpy`, dialect ablation, model matrix, retest) |
| `verify.py`, `gate_verify.py`, `verify_tier1_parity.py` | Geometric verification of produced meshes |
| `autoresearch_runner.py`, `colab_autoresearch*.py` | Automated performance hill-climbing |
| `ref_meshes/` | Reference meshes, as exported by upstream Forma |
| `results/` | Recorded results from upstream runs against Forma `v0.4.2` |

## What was changed in this fork

The scripts were updated to build and call the renamed binaries (`target/release/lumora`,
`crates/lumora-core`, and so on). **They have not been run since the rename.** They need
model API keys, Blender and Python packages (`trimesh`, `scipy`) that were not part of
this fork's test setup, so treat them as untested until you have run them yourself.

`ref_meshes/` and `results/` are byte-for-byte what upstream published. The results
were measured on upstream Forma and still use its name in their contents. Lumora reads
the reference meshes through its compatibility path for Forma-exported glTF files.
