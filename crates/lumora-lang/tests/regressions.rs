//! Regression tests for the script front-end: numeric literals and transactional rollback.

use lumora_core::Scene;
use lumora_lang::{eval_script, Dialect};

fn names(s: &Scene) -> Vec<String> {
    s.part_names()
}

#[test]
fn overflowing_numeric_literal_is_rejected() {
    // `1e999` parses to +inf and used to flow straight into vertex coordinates.
    let mut s = Scene::new();
    let err = eval_script(&mut s, Dialect::Pipe, "p = box(1, 1, 1) | move(1e999, 0, 0)").unwrap_err();
    assert!(err.contains("out of range"), "err={err}");
    assert!(names(&s).is_empty());

    let err = eval_script(&mut s, Dialect::Compact, "new p box 1e999 1 1").unwrap_err();
    assert!(!err.is_empty());
    assert!(names(&s).is_empty());
}

#[test]
fn deg_reports_overflow_instead_of_returning_infinity() {
    let mut s = Scene::new();
    let err = eval_script(&mut s, Dialect::Pipe, "p = box(1, 1, 1) | move(deg(1e308), 0, 0)").unwrap_err();
    assert!(err.contains("non-finite"), "err={err}");
}

#[test]
fn failed_script_restores_pre_eval_state_even_after_in_script_undo() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "a = box(1, 1, 1)").unwrap();
    eval_script(&mut s, Dialect::Pipe, "b = box(2, 2, 2)").unwrap();
    assert_eq!(names(&s), ["a", "b"]);

    // The in-script `undo()` consumes the snapshot the evaluator relied on for its own rollback,
    // so the failure used to pop one snapshot too many and silently discard part `b`.
    eval_script(&mut s, Dialect::Pipe, "c = box(3, 3, 3)\nundo()\nnope(").unwrap_err();
    assert_eq!(names(&s), ["a", "b"], "failed eval must leave the scene untouched");

    // Undo history is untouched as well: one undo steps back over the `b` eval.
    s.undo().unwrap();
    assert_eq!(names(&s), ["a"]);
}

#[test]
fn failed_script_restores_pre_eval_state_even_after_in_script_rollback() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "a = box(1, 1, 1)").unwrap();
    s.checkpoint("v1");
    eval_script(&mut s, Dialect::Pipe, "b = box(2, 2, 2)").unwrap();

    // `rollback()` pushes its own undo entry; the evaluator then popped that one instead of the
    // pre-eval snapshot, leaving the half-applied part `c` in the scene.
    eval_script(&mut s, Dialect::Pipe, "c = box(3, 3, 3)\nrollback(\"v1\")\nnope(").unwrap_err();
    assert_eq!(names(&s), ["a", "b"], "failed eval must leave the scene untouched");
}

#[test]
fn failed_script_keeps_the_default_export_part() {
    let mut s = Scene::new();
    eval_script(&mut s, Dialect::Pipe, "a = box(1, 1, 1)\nb = box(2, 2, 2)").unwrap();
    assert_eq!(s.last_part_name(), Some("b"));
    // The failing script touches `a` before erroring; the default export target must stay `b`.
    eval_script(&mut s, Dialect::Pipe, "a = box(5, 5, 5)\nnope(").unwrap_err();
    assert_eq!(s.last_part_name(), Some("b"));
}
