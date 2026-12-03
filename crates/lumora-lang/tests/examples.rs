//! Every script in `examples/` must evaluate to valid watertight solids in strict mode.

use lumora_core::Scene;
use lumora_lang::{eval_script, Dialect};
use std::path::Path;

#[test]
fn every_example_script_builds_a_valid_solid() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("lumora") {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        let mut scene = Scene::new();
        scene.strict_manifold = true;
        let obs = eval_script(&mut scene, Dialect::Pipe, &src).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(obs.ok, "{}: {}", path.display(), obs.text);
        count += 1;
    }
    assert!(count >= 4, "expected at least 4 example scripts, found {count}");
}
