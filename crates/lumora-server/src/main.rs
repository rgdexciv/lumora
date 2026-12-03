//! lumora-server: Zero-dependency multi-threaded headless HTTP/1.1 3D microservice.
//!
//! Designed as a lightweight (~1.3 MB, <5 MB scratch container) drop-in runtime service
//! replacing heavy headless cloud Blender workers for procedural 3D synthesis and runtime
//! asset processing (import .glb/.obj/.stl -> decimate/transform/boolean -> export).
//!
//! Endpoints:
//!   GET  /health          -> {"status":"ok","version":"<crate version>","workers":N}
//!   GET  /spec[?gbnf=1]   -> Lumora-Pipe language spec or GBNF grammar
//!   POST /v1/eval         -> Evaluate Lumora-Pipe with optional base64 in-memory `assets`
//!   POST /v1/process      -> Direct asset processor (import -> decimate/scale/center_z0 -> export)

use lumora_core::{MeshInvariants, Scene};
use lumora_lang::{eval_script, Dialect, SPEC_COMPACT, SPEC_PIPE, SPEC_PIPE_GBNF};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024; // 16 MB request cap

const MAX_WORKERS: usize = 64;
const MAX_HEAD_LINE_BYTES: usize = 8 * 1024; // request line / single header cap
const MAX_HEAD_LINES: usize = 64;

struct Config {
    bind: String,
    workers: usize,
}

/// Worker count from a CLI or environment value. Unparsable input falls back to `default`, and
/// the result is always clamped to `1..=MAX_WORKERS`: with zero workers nothing ever drains the
/// connection queue and every request is answered 503.
fn parse_workers(raw: Option<&str>, default: usize) -> usize {
    raw.and_then(|s| s.trim().parse::<usize>().ok())
        .unwrap_or(default)
        .clamp(1, MAX_WORKERS)
}

fn parse_args() -> Config {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut bind = std::env::var("LUMORA_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let default_workers = thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(4);
    let mut workers = parse_workers(std::env::var("LUMORA_WORKERS").ok().as_deref(), default_workers);

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bind" | "-b" if i + 1 < args.len() => {
                bind = args[i + 1].clone();
                i += 2;
            }
            "--workers" | "-w" if i + 1 < args.len() => {
                workers = parse_workers(Some(&args[i + 1]), default_workers);
                i += 2;
            }
            "-h" | "--help" => {
                println!(
                    "lumora-server {VERSION} — headless pure-Rust 3D HTTP microservice\n\
                     USAGE: lumora-server [--bind 127.0.0.1:8080] [--workers 4]\n\
                     ENDPOINTS:\n\
                       GET  /health\n\
                       GET  /spec[?gbnf=1]\n\
                       POST /v1/eval\n\
                       POST /v1/process"
                );
                std::process::exit(0);
            }
            _ => i += 1,
        }
    }
    Config { bind, workers }
}

/// Minimal pure-Rust RFC 4648 base64 decoder (zero external crates).
fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err(format!("invalid base64 byte 0x{b:02x}")),
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

struct HttpResponse {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn json(status: u16, reason: &'static str, val: Value) -> Self {
        Self {
            status,
            reason,
            content_type: "application/json; charset=utf-8",
            headers: Vec::new(),
            body: val.to_string().into_bytes(),
        }
    }

    fn text(status: u16, reason: &'static str, body: String) -> Self {
        Self {
            status,
            reason,
            content_type: "text/plain; charset=utf-8",
            headers: Vec::new(),
            body: body.into_bytes(),
        }
    }

    fn write_to(&self, stream: &mut TcpStream) {
        let mut head = format!(
            "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.status,
            self.reason,
            self.content_type,
            self.body.len()
        );
        for (k, v) in &self.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(&self.body);
        let _ = stream.flush();
    }
}

fn content_type_for(fmt: &str) -> &'static str {
    match fmt {
        "glb" => "model/gltf-binary",
        "obj" => "text/plain; charset=utf-8",
        "stl" => "model/stl",
        "3mf" => "model/3mf",
        "step" | "stp" => "application/step",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn handle_eval(body: &[u8]) -> HttpResponse {
    let t0 = Instant::now();
    let req: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": format!("invalid JSON: {e}") })),
    };
    let Some(code) = req.get("code").and_then(|v| v.as_str()) else {
        return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": "missing 'code' string" }));
    };
    let strict = req.get("strict").and_then(|v| v.as_bool()).unwrap_or(true);
    let dialect_s = req.get("dialect").and_then(|v| v.as_str()).unwrap_or("pipe");
    let dialect = match Dialect::parse_name(dialect_s) {
        Ok(d) => d,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    };
    let format = req
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("json")
        .trim_start_matches('.')
        .to_lowercase();
    let size = req.get("size").and_then(|v| v.as_u64()).unwrap_or(512) as usize;
    let part = req.get("part").and_then(|v| v.as_str());

    let mut scene = Scene::new();
    scene.strict_manifold = strict;
    scene.allow_fs_import = false; // Zero host filesystem access in multi-tenant server!
    scene.max_statements = 1_024;

    // Attach any uploaded in-memory base64 assets (for `load("item.glb")` inside scripts)
    if let Some(assets) = req.get("assets").and_then(|v| v.as_object()) {
        for (k, v) in assets {
            if let Some(b64) = v.as_str() {
                match base64_decode(b64) {
                    Ok(bytes) => scene.insert_asset(k.clone(), bytes),
                    Err(e) => {
                        return HttpResponse::json(
                            400,
                            "Bad Request",
                            json!({ "ok": false, "error": format!("asset '{k}' base64 decode: {e}") }),
                        )
                    }
                }
            }
        }
    }

    let obs = match eval_script(&mut scene, dialect, code) {
        Ok(o) => o,
        Err(e) => return HttpResponse::json(422, "Unprocessable Entity", json!({ "ok": false, "error": e })),
    };
    let ms = t0.elapsed().as_secs_f64() * 1000.0;

    if format == "json" || format == "text" {
        let mut resp = HttpResponse::json(200, "OK", json!({
            "ok": obs.ok,
            "elapsed_ms": (ms * 100.0).round() / 100.0,
            "text": obs.text,
            "parts": obs.parts,
        }));
        resp.headers.push(("X-Lumora-Exec-Ms".into(), format!("{ms:.2}")));
        return resp;
    }

    let mesh = match scene.merged_mesh(part) {
        Ok(m) => m,
        Err(e) => return HttpResponse::json(422, "Unprocessable Entity", json!({ "ok": false, "error": e.to_string() })),
    };
    let inv = MeshInvariants::compute(&mesh);
    let out_bytes = match format.as_str() {
        "png" => lumora_core::render::render_quad_png_bytes(&mesh, size),
        "svg" => lumora_core::render::render_blueprint_svg_string(&mesh, part.unwrap_or("LUMORA PART")).map(|s| s.into_bytes()),
        other => lumora_core::export::export_mesh_bytes(&mesh, other),
    };
    match out_bytes {
        Ok(bytes) => HttpResponse {
            status: 200,
            reason: "OK",
            content_type: content_type_for(&format),
            headers: vec![
                ("X-Lumora-Exec-Ms".into(), format!("{:.2}", t0.elapsed().as_secs_f64() * 1000.0)),
                ("X-Lumora-Watertight".into(), inv.watertight.to_string()),
                ("X-Lumora-NonManifold".into(), inv.non_manifold_edges.to_string()),
                ("X-Lumora-Verts".into(), inv.verts.to_string()),
                ("X-Lumora-Faces".into(), inv.faces.to_string()),
            ],
            body: bytes,
        },
        Err(e) => HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    }
}

fn handle_process(body: &[u8]) -> HttpResponse {
    let t0 = Instant::now();
    let req: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": format!("invalid JSON: {e}") })),
    };
    let Some(b64) = req.get("asset_base64").and_then(|v| v.as_str()) else {
        return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": "missing 'asset_base64'" }));
    };
    let in_fmt = req.get("input_format").and_then(|v| v.as_str()).unwrap_or("glb");
    let out_fmt = req
        .get("output_format")
        .and_then(|v| v.as_str())
        .unwrap_or("glb")
        .trim_start_matches('.')
        .to_lowercase();
    let size = req.get("size").and_then(|v| v.as_u64()).unwrap_or(512) as usize;

    let raw = match base64_decode(b64) {
        Ok(b) => b,
        Err(e) => return HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    };
    let yup = req.get("yup").and_then(|v| v.as_bool());
    let mut mesh = match lumora_core::import::import_mesh_bytes_with_opts(&raw, in_fmt, yup) {
        Ok(m) => m,
        Err(e) => return HttpResponse::json(422, "Unprocessable Entity", json!({ "ok": false, "error": e })),
    };

    if let Some(arr) = req.get("scale").and_then(|v| v.as_array()).filter(|a| a.len() == 3) {
        let sx = arr[0].as_f64().unwrap_or(1.0);
        let sy = arr[1].as_f64().unwrap_or(1.0);
        let sz = arr[2].as_f64().unwrap_or(1.0);
        if sx.is_finite() && sy.is_finite() && sz.is_finite() && sx.abs() > 1e-6 && sy.abs() > 1e-6 && sz.abs() > 1e-6 {
            mesh.scale(lumora_core::math::Vec3::new(sx, sy, sz));
        }
    }
    if req.get("center_z0").and_then(|v| v.as_bool()).unwrap_or(false) {
        let bb = mesh.aabb();
        let c = bb.center();
        mesh.translate(lumora_core::math::Vec3::new(-c.x, -c.y, -bb.min.z));
    }
    if let Some(ratio) = req.get("decimate").and_then(|v| v.as_f64()) {
        let target_faces = req.get("target_faces").and_then(|v| v.as_u64()).map(|n| n as usize);
        mesh = match lumora_core::ops::decimate_mesh(&mesh, ratio, target_faces, 1) {
            Ok(m) => m,
            Err(e) => return HttpResponse::json(422, "Unprocessable Entity", json!({ "ok": false, "error": e })),
        };
    }

    let inv = MeshInvariants::compute(&mesh);
    let out_bytes = match out_fmt.as_str() {
        "png" => lumora_core::render::render_quad_png_bytes(&mesh, size),
        "svg" => lumora_core::render::render_blueprint_svg_string(&mesh, "PROCESSED ITEM").map(|s| s.into_bytes()),
        other => lumora_core::export::export_mesh_bytes(&mesh, other),
    };
    match out_bytes {
        Ok(bytes) => HttpResponse {
            status: 200,
            reason: "OK",
            content_type: content_type_for(&out_fmt),
            headers: vec![
                ("X-Lumora-Exec-Ms".into(), format!("{:.2}", t0.elapsed().as_secs_f64() * 1000.0)),
                ("X-Lumora-Watertight".into(), inv.watertight.to_string()),
                ("X-Lumora-NonManifold".into(), inv.non_manifold_edges.to_string()),
                ("X-Lumora-Verts".into(), inv.verts.to_string()),
                ("X-Lumora-Faces".into(), inv.faces.to_string()),
            ],
            body: bytes,
        },
        Err(e) => HttpResponse::json(400, "Bad Request", json!({ "ok": false, "error": e })),
    }
}

fn handle_connection(mut stream: TcpStream, workers: usize) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let head = match read_head(&mut reader) {
        Ok(Some(h)) => h,
        Ok(None) => return,
        Err(resp) => {
            resp.write_to(&mut stream);
            return;
        }
    };

    let content_len: usize = match head.headers.get("content-length") {
        None => 0,
        Some(v) => match v.parse() {
            Ok(n) => n,
            Err(_) => {
                HttpResponse::json(400, "Bad Request", json!({ "error": "invalid Content-Length" })).write_to(&mut stream);
                return;
            }
        },
    };
    if content_len > MAX_BODY_BYTES {
        HttpResponse::json(413, "Payload Too Large", json!({ "error": format!("payload exceeds {MAX_BODY_BYTES} bytes") })).write_to(&mut stream);
        return;
    }
    // Clients such as curl send `Expect: 100-continue` for bodies over 1 KB and then wait about a
    // second for this interim response before uploading anything.
    let expects_continue = head
        .headers
        .get("expect")
        .is_some_and(|v| v.eq_ignore_ascii_case("100-continue"));
    if content_len > 0 && expects_continue {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }
    let mut body = vec![0u8; content_len];
    if content_len > 0 && reader.read_exact(&mut body).is_err() {
        HttpResponse::json(400, "Bad Request", json!({ "error": "incomplete request body" })).write_to(&mut stream);
        return;
    }

    let resp = catch_unwind(AssertUnwindSafe(|| route(&head.method, &head.path, &head.query, &body, workers)))
        .unwrap_or_else(|_| HttpResponse::json(500, "Internal Server Error", json!({ "ok": false, "error": "internal worker panic recovered" })));

    resp.write_to(&mut stream);
}

enum HeadLine {
    Line(String),
    Eof,
    TooLong,
}

/// Read one newline-terminated line of the request head, refusing anything longer than
/// `MAX_HEAD_LINE_BYTES`. A plain `read_line` buffers without limit, so a client that never sends
/// a newline could grow the worker's memory indefinitely.
fn read_head_line<R: BufRead>(reader: &mut R) -> HeadLine {
    let mut buf = Vec::new();
    match reader.by_ref().take(MAX_HEAD_LINE_BYTES as u64 + 1).read_until(b'\n', &mut buf) {
        Ok(0) | Err(_) => HeadLine::Eof,
        Ok(_) if buf.last() != Some(&b'\n') && buf.len() > MAX_HEAD_LINE_BYTES => HeadLine::TooLong,
        Ok(_) => HeadLine::Line(String::from_utf8_lossy(&buf).into_owned()),
    }
}

struct RequestHead {
    method: String,
    path: String,
    query: String,
    headers: HashMap<String, String>,
}

/// Parse the request line and headers. `Ok(None)` means the peer closed before sending anything.
fn read_head<R: BufRead>(reader: &mut R) -> Result<Option<RequestHead>, HttpResponse> {
    let req_line = match read_head_line(reader) {
        HeadLine::Line(l) => l,
        HeadLine::Eof => return Ok(None),
        HeadLine::TooLong => {
            return Err(HttpResponse::json(414, "URI Too Long", json!({ "error": format!("request line exceeds {MAX_HEAD_LINE_BYTES} bytes") })))
        }
    };
    let mut parts = req_line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Err(HttpResponse::json(400, "Bad Request", json!({ "error": "malformed HTTP request" })));
    };
    // Routes are matched on the path alone; the query string is carried separately.
    let (path, query) = target.split_once('?').unwrap_or((target, ""));

    let mut headers: HashMap<String, String> = HashMap::new();
    let mut lines = 0usize;
    loop {
        let line = match read_head_line(reader) {
            HeadLine::Line(l) => l,
            HeadLine::Eof => break,
            HeadLine::TooLong => {
                return Err(HttpResponse::json(431, "Request Header Fields Too Large", json!({ "error": format!("header line exceeds {MAX_HEAD_LINE_BYTES} bytes") })))
            }
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        // Count lines, not distinct names: repeating one header name must not bypass the cap.
        lines += 1;
        if lines > MAX_HEAD_LINES {
            return Err(HttpResponse::json(431, "Request Header Fields Too Large", json!({ "error": "too many headers" })));
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    Ok(Some(RequestHead {
        method: method.to_string(),
        path: path.to_string(),
        query: query.to_string(),
        headers,
    }))
}

fn route(method: &str, path: &str, query: &str, body: &[u8], workers: usize) -> HttpResponse {
    let has_param = |kv: &str| query.split('&').any(|p| p == kv);
    match (method, path) {
        ("GET", "/health") => HttpResponse::json(200, "OK", json!({
            "status": "ok",
            "version": VERSION,
            "workers": workers,
        })),
        ("GET", "/spec") => {
            if has_param("gbnf=1") {
                HttpResponse::text(200, "OK", SPEC_PIPE_GBNF.to_string())
            } else if has_param("dialect=compact") {
                HttpResponse::text(200, "OK", SPEC_COMPACT.to_string())
            } else {
                HttpResponse::text(200, "OK", SPEC_PIPE.to_string())
            }
        }
        ("POST", "/v1/eval") => handle_eval(body),
        ("POST", "/v1/process") => handle_process(body),
        _ => HttpResponse::json(404, "Not Found", json!({ "error": format!("unknown route {method} {path}") })),
    }
}

fn main() {
    let cfg = parse_args();
    let listener = TcpListener::bind(&cfg.bind).unwrap_or_else(|e| {
        eprintln!("ERR: failed to bind {}: {e}", cfg.bind);
        std::process::exit(1);
    });
    eprintln!("lumora-server {VERSION} listening on http://{} (workers={})", cfg.bind, cfg.workers);

    // Bounded worker pool using standard library channels (zero external crates)
    let (tx, rx) = mpsc::sync_channel::<TcpStream>(cfg.workers * 8);
    let rx = Arc::new(Mutex::new(rx));
    let n_workers = cfg.workers;
    for _ in 0..n_workers {
        let r = Arc::clone(&rx);
        thread::spawn(move || loop {
            let conn = {
                let guard = match r.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                match guard.recv() {
                    Ok(s) => s,
                    Err(_) => break,
                }
            };
            handle_connection(conn, n_workers);
        });
    }

    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                if let Err(mpsc::TrySendError::Full(mut s)) = tx.try_send(stream) {
                    HttpResponse::json(503, "Service Unavailable", json!({ "error": "worker queue saturated" }))
                        .write_to(&mut s);
                }
            }
            Err(e) => eprintln!("WARN: accept failed: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn head(raw: &str) -> Result<Option<RequestHead>, u16> {
        read_head(&mut Cursor::new(raw.as_bytes().to_vec())).map_err(|resp| resp.status)
    }

    #[test]
    fn worker_count_is_clamped_and_never_zero() {
        assert_eq!(parse_workers(Some("0"), 4), 1);
        assert_eq!(parse_workers(Some("999"), 4), MAX_WORKERS);
        assert_eq!(parse_workers(Some(" 6 "), 4), 6);
        assert_eq!(parse_workers(Some("many"), 4), 4);
        assert_eq!(parse_workers(None, 4), 4);
    }

    #[test]
    fn head_splits_path_from_query_and_lowercases_header_names() {
        let h = head("POST /v1/eval?trace=1 HTTP/1.1\r\nContent-Length: 12\r\nExpect: 100-continue\r\n\r\n")
            .unwrap()
            .unwrap();
        assert_eq!((h.method.as_str(), h.path.as_str(), h.query.as_str()), ("POST", "/v1/eval", "trace=1"));
        assert_eq!(h.headers.get("content-length").map(String::as_str), Some("12"));
        assert_eq!(h.headers.get("expect").map(String::as_str), Some("100-continue"));
    }

    #[test]
    fn closed_connection_and_malformed_request_line() {
        assert!(head("").unwrap().is_none());
        assert_eq!(head("GARBAGE\r\n\r\n").err(), Some(400));
    }

    #[test]
    fn oversized_head_lines_are_refused() {
        let long = "a".repeat(MAX_HEAD_LINE_BYTES + 16);
        assert_eq!(head(&format!("GET /health HTTP/1.1\r\nX-Big: {long}\r\n\r\n")).err(), Some(431));
        // No newline at all: must stop at the cap instead of buffering the whole stream.
        assert_eq!(head(&"a".repeat(4 * MAX_HEAD_LINE_BYTES)).err(), Some(414));
        // A line of exactly the cap (newline included) is still accepted.
        let pad = "a".repeat(MAX_HEAD_LINE_BYTES - "X-Pad: \r\n".len());
        assert!(head(&format!("GET /health HTTP/1.1\r\nX-Pad: {pad}\r\n\r\n")).unwrap().is_some());
    }

    #[test]
    fn repeated_header_names_cannot_bypass_the_header_cap() {
        let mut raw = String::from("GET /health HTTP/1.1\r\n");
        for _ in 0..=MAX_HEAD_LINES {
            raw.push_str("X-Same: 1\r\n");
        }
        raw.push_str("\r\n");
        assert_eq!(head(&raw).err(), Some(431));
    }

    #[test]
    fn routes_match_on_path_only() {
        assert_eq!(route("GET", "/health", "probe=1", &[], 2).status, 200);
        assert_eq!(route("GET", "/healthz", "", &[], 2).status, 404);
        assert_eq!(route("GET", "/specfoo", "", &[], 2).status, 404);
        assert_eq!(route("GET", "/spec", "gbnf=1", &[], 2).body, SPEC_PIPE_GBNF.as_bytes());
        assert_eq!(route("GET", "/spec", "x=1&dialect=compact", &[], 2).body, SPEC_COMPACT.as_bytes());
        assert_eq!(route("GET", "/spec", "", &[], 2).body, SPEC_PIPE.as_bytes());
        assert_eq!(route("POST", "/v1/eval", "", b"not json", 2).status, 400);
    }

    #[test]
    fn eval_endpoint_returns_json_observation() {
        let resp = route("POST", "/v1/eval", "", br#"{"code":"p = box(1, 2, 3)"}"#, 2);
        assert_eq!(resp.status, 200);
        let v: Value = serde_json::from_slice(&resp.body).unwrap();
        assert_eq!(v["ok"], true);
        assert!(v["text"].as_str().unwrap().contains("WT=ok"));
    }

    #[test]
    fn base64_decodes_standard_and_url_safe_alphabets() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("-_-_").unwrap(), base64_decode("+/+/").unwrap());
        assert!(base64_decode("a*b").is_err());
    }
}
