//! Files served to the interface, and the automated tests' routes (BORNE_DEBUG_INPUT=1).

use super::*;

pub(super) fn route(req: Request, app: &Shared, roots: &[PathBuf], method: &Method, parts: &[&str], q: &str) -> Option<Request> {
    match (method, parts) {
        // Automated tests: the interface saves a picture of its window (reports/shots/<name>.png).
        (Method::Post, ["api", "v1", "debug", "shot"]) if app.debug_input => {
            let name = query(q, "name").unwrap_or_default();
            if name.is_empty() || name.len() > 40 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return err(req, 400, "a name of letters, digits and dashes");
            }
            let dir = app.paths.reports().join("shots");
            if let Err(e) = std::fs::create_dir_all(&dir) {
                return err(req, 500, &e.to_string());
            }
            let path = dir.join(format!("{name}.png"));
            let _ = std::fs::remove_file(&path);
            app.emit(json!({ "type": "shot", "path": path }));
            ok(req, json!({ "path": path }))
        }
        (Method::Post, ["api", "v1", "debug", "stick"]) if app.debug_input => {
            let f = |k: &str| query(q, k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0).clamp(-1.0, 1.0);
            app.emit(json!({ "type": "stick", "x": f("x"), "y": f("y") }));
            ok(req, json!({ "ok": true }))
        }
        // Automated tests: pads as connected, by their names (?names=A,B,C); the real pads come
        // back when one connects or goes.
        (Method::Post, ["api", "v1", "debug", "pads"]) if app.debug_input => {
            let names: Vec<String> = query(q, "names").unwrap_or_default().split(',').filter(|n| !n.is_empty()).map(String::from).collect();
            let mut s = app.pads.lock().unwrap_or_else(|e| e.into_inner());
            s.guids = vec!["030000005e0400008e02000014010000".into(); names.len()];
            s.ids = vec![(0x045e, 0x028e); names.len()];
            s.os_names = names.clone();
            s.pads = names;
            s.last = Some(0);
            ok(req, json!({ "ok": true }))
        }
        (Method::Post, ["api", "v1", "debug", "pad"]) if app.debug_input => {
            const OK: [&str; 16] =
                ["up", "down", "left", "right", "a", "b", "x", "y", "start", "select", "lb", "rb", "lt", "rt", "r3", "l3"];
            match query(q, "action") {
                Some(a) if OK.contains(&a.as_str()) => {
                    // &place=N: as pressed on the pad at that place (debug/pads declares them).
                    let place = query(q, "place").and_then(|p| p.parse::<usize>().ok());
                    app.emit(json!({ "type": "pad", "action": a, "pad": "test", "place": place, "repeat": false }));
                    ok(req, json!({ "ok": true }))
                }
                // A pad button pressed while the controls wait for one ("capture:x").
                Some(a) if a.starts_with("capture:") => {
                    app.emit(json!({ "type": "capture", "button": a.trim_start_matches("capture:"), "pad": "test", "vendor": 0 }));
                    ok(req, json!({ "ok": true }))
                }
                _ => err(req, 400, "unknown action"),
            }
        }
        (Method::Get, ["file"]) => match query(q, "path") {
            Some(p) => serve_file(req, &p, roots),
            None => {
                let _ = req.respond(Response::empty(StatusCode(400)));
                None
            }
        },
        _ => Some(req),
    }
}
