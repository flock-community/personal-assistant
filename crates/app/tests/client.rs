//! The backend serves the built React client from `server.client_dir`, in place of its own pages.

use std::path::Path;

use pa_app::config::{Config, Environment};
use topcoat::router::request::Request;
use topcoat::router::response::Response;
use topcoat::router::{Body, Router};

struct NoVars;

impl Environment for NoVars {
    fn var(&self, _: &str) -> Option<String> {
        None
    }
}

const INDEX: &str = "<!doctype html><title>client</title><div id=\"root\"></div>";

/// A folder shaped like `client/dist`.
fn built_client(dir: &Path) {
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), INDEX).unwrap();
    std::fs::write(dir.join("sw.js"), "self.skipWaiting();").unwrap();
    std::fs::write(dir.join("manifest.webmanifest"), "{}").unwrap();
    std::fs::write(dir.join("assets/index-abc123.js"), "console.log(1);").unwrap();
    // A file named as an endpoint of the API is.
    std::fs::write(dir.join("sessions"), "not the API").unwrap();
}

fn config(dir: &Path, client_dir: &Path) -> Config {
    let mut config = Config::default();
    config.database.path = dir.join("client.db");
    config.server.client_dir = client_dir.into();
    config
}

async fn send(router: &Router, method: &str, uri: &str, headers: &[(&str, &str)]) -> Response {
    let mut request = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    router.handle(request.body(Body::empty()).unwrap()).await
}

async fn text(response: Response) -> String {
    let bytes = topcoat::router::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[tokio::test]
async fn the_client_is_served_at_the_root_with_its_files_and_the_api_keeps_its_paths() {
    let dir = tempfile::TempDir::new().unwrap();
    let dist = dir.path().join("dist");
    built_client(&dist);
    let router = pa_app::compose(&config(dir.path(), &dist), &NoVars).unwrap().router;

    let index = send(&router, "GET", "/", &[]).await;
    assert_eq!(index.status(), 200);
    assert_eq!(index.headers()["content-type"], "text/html; charset=utf-8");
    assert_eq!(index.headers()["cache-control"], "no-cache");
    assert_eq!(text(index).await, INDEX);

    for (path, media_type, body) in [
        ("/assets/index-abc123.js", "text/javascript", "console.log(1);"),
        ("/sw.js", "text/javascript", "self.skipWaiting();"),
        ("/manifest.webmanifest", "application/manifest+json", "{}"),
    ] {
        let file = send(&router, "GET", path, &[]).await;
        assert_eq!(file.status(), 200, "{path}");
        assert_eq!(file.headers()["content-type"], media_type, "{path}");
        assert_eq!(file.headers()["cache-control"], "no-cache", "{path}");
        assert_eq!(text(file).await, body, "{path}");
    }

    let sessions = send(&router, "GET", "/sessions", &[]).await;
    assert_eq!(sessions.headers()["content-type"], "application/json");
    assert_eq!(text(sessions).await, "[]");
    assert_eq!(send(&router, "GET", "/models", &[]).await.headers()["content-type"], "application/json");
}

#[tokio::test]
async fn an_unchanged_file_is_not_sent_again_and_a_missing_one_is_not_found() {
    let dir = tempfile::TempDir::new().unwrap();
    let dist = dir.path().join("dist");
    built_client(&dist);
    let router = pa_app::compose(&config(dir.path(), &dist), &NoVars).unwrap().router;

    let first = send(&router, "GET", "/assets/index-abc123.js", &[]).await;
    let modified = first.headers()["last-modified"].to_str().unwrap().to_string();
    let again = send(&router, "GET", "/assets/index-abc123.js", &[("if-modified-since", &modified)]).await;
    assert_eq!(again.status(), 304);
    assert_eq!(again.headers()["cache-control"], "no-cache");

    // The pages are not served next to the client, and a path outside the folder is not a file of it.
    for path in ["/assets/gone.js", "/settings", "/s/1", "/assets/app.css", "/..%2Fclient.db", "/assets"] {
        assert_eq!(send(&router, "GET", path, &[]).await.status(), 404, "{path}");
    }
}

#[tokio::test]
async fn a_page_of_another_site_may_not_post_while_the_client_is_served() {
    let dir = tempfile::TempDir::new().unwrap();
    let dist = dir.path().join("dist");
    built_client(&dist);
    let router = pa_app::compose(&config(dir.path(), &dist), &NoVars).unwrap().router;

    let cross_site = [("origin", "https://evil.example"), ("sec-fetch-site", "cross-site")];
    assert_eq!(send(&router, "POST", "/sessions", &cross_site).await.status(), 403);
}

#[tokio::test]
async fn without_a_client_folder_the_pages_are_served() {
    let dir = tempfile::TempDir::new().unwrap();
    let router = pa_app::compose(&config(dir.path(), Path::new("")), &NoVars).unwrap().router;

    let home = send(&router, "GET", "/", &[]).await;
    assert_eq!(home.status(), 200);
    assert!(text(home).await.contains("New session"));
    assert_eq!(send(&router, "GET", "/sw.js", &[]).await.status(), 404);
}

#[tokio::test]
async fn a_client_folder_without_a_built_client_stops_the_start() {
    let dir = tempfile::TempDir::new().unwrap();
    let empty = dir.path().join("dist");
    std::fs::create_dir_all(&empty).unwrap();

    let refused = pa_app::compose(&config(dir.path(), &empty), &NoVars).err().expect("refused");
    assert!(format!("{refused:#}").contains("server.client_dir"));
}
