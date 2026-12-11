//! The built React client (`client/dist`), served by the backend from a folder on disk, so the client needs no
//! `vite preview` in front of the backend. `/` answers with `index.html`; every other path that the JSON API does not
//! take is a file of the folder. The client keeps its views in the fragment (`#/mail`), so no other path needs
//! `index.html`.
//!
//! Every answer carries `Cache-Control: no-cache`: the browser asks again each time and gets a 304 while the file is
//! unchanged. Without it a browser may keep an old `index.html` after an update, which names chunks that are gone.

use std::borrow::Cow;
use std::path::{Path as FsPath, PathBuf};

use topcoat::context::Cx;
use topcoat::router::error::not_found;
use topcoat::router::response::Response;
use topcoat::router::{
    Body, DirectoryRoute, HeaderValue, IntoPath, Method, Methods, Path, Route, RouteFuture, RouteId,
    RouterBuilder, header,
};

const INDEX: &str = "index.html";

/// Registers the client in `dir`. The JSON API's routes win over a file of the same path.
pub fn routes(builder: RouterBuilder, dir: &FsPath) -> RouterBuilder {
    builder
        .route(Index { id: RouteId::new(), path: "/".into_path(), file: dir.join(INDEX) })
        .route(Files(DirectoryRoute::new("/{*file}", dir)))
}

/// Whether `dir` holds a built client.
pub fn is_built(dir: &FsPath) -> bool {
    dir.join(INDEX).is_file()
}

fn revalidated(mut response: Response) -> Response {
    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

struct Index {
    id: RouteId,
    path: Cow<'static, Path>,
    file: PathBuf,
}

impl Route for Index {
    fn id(&self) -> RouteId {
        self.id
    }

    fn methods(&self) -> Methods<'_> {
        Methods::Only(&[Method::GET])
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn handle<'cx>(&'cx self, _cx: &'cx Cx, _body: Body) -> RouteFuture<'cx> {
        Box::pin(async move {
            let Ok(page) = tokio::fs::read(&self.file).await else { return Err(not_found().into()) };
            let response = Response::builder()
                .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                .body(Body::from(page))?;
            Ok(revalidated(response))
        })
    }
}

struct Files(DirectoryRoute);

impl Route for Files {
    fn id(&self) -> RouteId {
        self.0.id()
    }

    fn methods(&self) -> Methods<'_> {
        self.0.methods()
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn handle<'cx>(&'cx self, cx: &'cx Cx, body: Body) -> RouteFuture<'cx> {
        Box::pin(async move { Ok(revalidated(self.0.handle(cx, body).await?)) })
    }
}
