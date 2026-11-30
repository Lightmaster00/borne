//! ScreenScraper: the account, the media, corrections.

use super::*;

pub(super) fn route(mut req: Request, app: &Shared, _roots: &[PathBuf], method: &Method, parts: &[&str], q: &str) -> Option<Request> {
    match (method, parts) {
        (Method::Get, ["api", "v1", "screenscraper", "report"]) => ok(req, crate::screenscraper::report(app)),
        (Method::Get, ["api", "v1", "screenscraper", "search"]) => {
            let name = query(q, "q").unwrap_or_default();
            match crate::screenscraper::search(app, &name, &query(q, "platform").unwrap_or_default()) {
                Ok(v) => ok(req, v),
                Err(e) => err(req, 502, &e),
            }
        }
        (Method::Post, ["api", "v1", "screenscraper", "pause"]) => {
            let b = body_json(&mut req);
            crate::screenscraper::pause(app, b["paused"].as_bool().unwrap_or(true));
            ok(req, crate::screenscraper::status(app))
        }
        (Method::Post, ["api", "v1", "screenscraper", "stop"]) => {
            crate::screenscraper::stop(app);
            ok(req, crate::screenscraper::status(app))
        }
        (Method::Get, ["api", "v1", "screenscraper"]) => ok(req, crate::screenscraper::status(app)),
        (Method::Post, ["api", "v1", "screenscraper"]) => {
            let b = body_json(&mut req);
            let c = crate::screenscraper::Credentials {
                user: b["user"].as_str().unwrap_or_default().trim().to_string(),
                password: b["password"].as_str().unwrap_or_default().to_string(),
            };
            if c.user.is_empty() || c.password.is_empty() {
                return err(req, 400, "user and password are required");
            }
            match crate::screenscraper::save(app, &c) {
                Ok(info) => {
                    crate::screenscraper::start(app, false);
                    ok(req, json!({ "account": info, "status": crate::screenscraper::status(app) }))
                }
                Err(e) => err(req, 400, &e),
            }
        }
        (Method::Delete, ["api", "v1", "screenscraper"]) => {
            crate::screenscraper::forget(app);
            ok(req, crate::screenscraper::status(app))
        }
        (Method::Post, ["api", "v1", "screenscraper", "fetch"]) => {
            let again = body_json(&mut req)["again"].as_bool().unwrap_or(false);
            if !too_soon("screenscraper", 3) {
                crate::screenscraper::start(app, again);
            }
            ok(req, crate::screenscraper::status(app))
        }
        _ => Some(req),
    }
}
