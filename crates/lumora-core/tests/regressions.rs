//! Regression tests for importer hardening and upstream-file compatibility.

use lumora_core::export::write_glb_bytes;
use lumora_core::import::{read_glb_bytes, read_obj_bytes};
use serde_json::{json, Value};
use std::sync::mpsc;
use std::time::Duration;

/// Assemble a binary glTF container from a JSON document and a BIN payload.
fn glb(doc: &Value, bin: &[u8]) -> Vec<u8> {
    let mut j = doc.to_string().into_bytes();
    while j.len() % 4 != 0 {
        j.push(b' ');
    }
    let mut b = bin.to_vec();
    while b.len() % 4 != 0 {
        b.push(0);
    }
    let total = 12 + 8 + j.len() + 8 + b.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(j.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&j);
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&b);
    out
}

/// One triangle as three float32 VEC3 positions (36 bytes).
fn tri_bin() -> Vec<u8> {
    let mut bin = Vec::new();
    for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
        for c in p {
            bin.extend_from_slice(&c.to_le_bytes());
        }
    }
    bin
}

/// Split a GLB produced by the exporter into its JSON document and BIN payload.
fn split_glb(bytes: &[u8]) -> (Value, Vec<u8>) {
    let jlen = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let doc: Value = serde_json::from_slice(&bytes[20..20 + jlen]).unwrap();
    let bin = bytes[20 + jlen + 8..].to_vec();
    (doc, bin)
}

#[test]
fn glb_position_count_overflow_is_an_error_not_a_panic() {
    // (count - 1) * byteStride overflows usize; this used to panic instead of failing cleanly.
    let doc = json!({
        "asset": {"version": "2.0"},
        "buffers": [{"byteLength": 36}],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36, "byteStride": 16}],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 2305843009213693953u64, "type": "VEC3"}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}]
    });
    let bytes = glb(&doc, &tri_bin());
    let res = std::panic::catch_unwind(|| read_glb_bytes(&bytes));
    assert!(matches!(res, Ok(Err(_))), "expected clean error, got {:?}", res.map(|r| r.map(|_| ())));
}

#[test]
fn glb_index_count_overflow_is_an_error_not_a_panic() {
    let mut bin = tri_bin();
    for i in [0u32, 1, 2] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    let doc = json!({
        "asset": {"version": "2.0"},
        "buffers": [{"byteLength": 48}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 36},
            {"buffer": 0, "byteOffset": 36, "byteLength": 12}
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5125, "count": 9223372036854775808u64, "type": "SCALAR"}
        ],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}]
    });
    let bytes = glb(&doc, &bin);
    let res = std::panic::catch_unwind(|| read_glb_bytes(&bytes));
    assert!(matches!(res, Ok(Err(_))), "expected clean error, got {:?}", res.map(|r| r.map(|_| ())));
}

#[test]
fn glb_non_float_positions_are_rejected() {
    // Quantized (u16) positions must not be reinterpreted as float32 garbage.
    let doc = json!({
        "asset": {"version": "2.0"},
        "buffers": [{"byteLength": 36}],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36}],
        "accessors": [{"bufferView": 0, "componentType": 5123, "count": 3, "type": "VEC3"}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}]
    });
    let err = read_glb_bytes(&glb(&doc, &tri_bin())).unwrap_err();
    assert!(err.contains("componentType"), "err={err}");
}

#[test]
fn glb_cyclic_node_graph_terminates() {
    // Two nodes that list each other (and themselves) as children: a depth-only guard explores
    // 2^64 paths. Each node must be visited at most once.
    let doc = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [
            {"mesh": 0, "children": [0, 1]},
            {"children": [0, 1]}
        ],
        "buffers": [{"byteLength": 36}],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 36}],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}]
    });
    let bytes = glb(&doc, &tri_bin());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(read_glb_bytes(&bytes).map(|m| m.faces.len()));
    });
    let res = rx.recv_timeout(Duration::from_secs(10)).expect("GLB import did not terminate");
    assert_eq!(res, Ok(1));
}

#[test]
fn glb_legacy_forma_yup_flag_is_still_honored() {
    // Files written by the upstream Forma engine carry `asset.extras.forma_yup`.
    let mut orig = lumora_core::primitives::make_box(4.0, 2.0, 1.0, 1);
    orig.translate(lumora_core::math::Vec3::new(0.5, -1.0, 3.0));
    let (mut doc, bin) = split_glb(&write_glb_bytes(&orig, true).unwrap());
    assert_eq!(doc["asset"]["extras"]["lumora_yup"].as_bool(), Some(true));
    assert!(doc["asset"]["generator"].as_str().unwrap().starts_with("lumora-core "));
    doc["asset"] = json!({"version": "2.0", "generator": "forma-core 0.4", "extras": {"forma_yup": true}});

    let rt = read_glb_bytes(&glb(&doc, &bin)).unwrap();
    assert!((rt.aabb().min - orig.aabb().min).len() < 1e-4, "{:?}", rt.aabb().min);
    assert!((rt.aabb().max - orig.aabb().max).len() < 1e-4, "{:?}", rt.aabb().max);
}

#[test]
fn obj_extreme_negative_index_is_an_error_not_a_panic() {
    let src = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -9223372036854775808 1 2\n";
    let res = std::panic::catch_unwind(|| read_obj_bytes(src));
    assert!(matches!(res, Ok(Err(_))), "expected clean error, got {:?}", res.map(|r| r.map(|_| ())));
}
