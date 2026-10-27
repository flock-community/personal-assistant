//! The cross-origin check of every request: the JSON API, the reply stream and the pages. It is topcoat's origin
//! policy with patterns for the trusted origins, which topcoat compares exactly: a state-changing request or a
//! WebSocket handshake from a page of another origin is refused with 403 unless a trusted pattern matches its origin.
//!
//! A pattern is an origin (`https://assistant.example`) in which `*` stands for any run of host characters
//! (`https://*.ts.net`), and whose port may be `[*]`, any port or none (`http://localhost:[*]`), or a list
//! (`http://127.0.0.1:[5173,4173]`). `*` alone trusts every origin. Matching ignores ASCII case.

use regex::Regex;
use topcoat::context::Cx;
use topcoat::router::error::forbidden;
use topcoat::router::request::{headers, method, uri};
use topcoat::router::{Body, Layer, LayerFuture, Method, Next, OriginPolicy, Path, RouterBuilder, header};

#[derive(Debug, thiserror::Error)]
#[error("server.trusted_origins: {0:?} is not an origin or origin pattern")]
pub struct InvalidOrigin(pub String);

#[derive(Clone, Debug)]
pub struct TrustedOrigins {
    patterns: Vec<Pattern>,
}

impl TrustedOrigins {
    pub fn new<I>(patterns: I) -> Result<Self, InvalidOrigin>
    where
        I: IntoIterator,
        I::Item: AsRef<str>,
    {
        let patterns = patterns
            .into_iter()
            .map(|p| Pattern::parse(p.as_ref()).ok_or_else(|| InvalidOrigin(p.as_ref().to_string())))
            .collect::<Result<_, _>>()?;
        Ok(Self { patterns })
    }

    /// Puts this check in place of topcoat's origin policy on every request the router takes.
    pub fn guard(self, builder: RouterBuilder) -> RouterBuilder {
        builder.origin_policy(OriginPolicy::dangerous_disable()).layer(self)
    }

    fn trusts(&self, origin: &str) -> bool {
        let origin = origin.trim_end_matches('/').to_ascii_lowercase();
        self.patterns.iter().any(|pattern| pattern.matches(&origin))
    }

    fn allows(&self, cx: &Cx) -> bool {
        let headers = headers(cx);
        let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
        let websocket =
            header(header::UPGRADE.as_str()).is_some_and(|v| v.trim().eq_ignore_ascii_case("websocket"));
        if !websocket && matches!(*method(cx), Method::GET | Method::HEAD | Method::OPTIONS) {
            return true;
        }
        let origin = header(header::ORIGIN.as_str());
        if origin.is_some_and(|origin| self.trusts(origin)) {
            return true;
        }
        if let Some(site) = header("sec-fetch-site") {
            return matches!(site, "same-origin" | "none");
        }
        // An older browser sends no Sec-Fetch-Site: its own origin names the host it posts to.
        let Some(origin) = origin else { return true };
        let host = header(header::HOST.as_str()).or_else(|| uri(cx).authority().map(|a| a.as_str()));
        origin
            .split_once("://")
            .zip(host)
            .is_some_and(|((_, origin), host)| origin.eq_ignore_ascii_case(host))
    }
}

impl Layer for TrustedOrigins {
    fn path(&self) -> Option<&Path> {
        None
    }

    fn handle<'a>(&'a self, cx: &'a Cx, body: Body, next: Next<'a>) -> LayerFuture<'a> {
        if self.allows(cx) { next.run(cx, body) } else { Box::pin(async { Err(forbidden().into()) }) }
    }
}

/// An origin pattern as one anchored expression over the lowercased origin.
#[derive(Clone, Debug)]
struct Pattern(Regex);

impl Pattern {
    fn parse(pattern: &str) -> Option<Self> {
        let pattern = pattern.trim().to_ascii_lowercase();
        if pattern == "*" {
            return Regex::new(".*").ok().map(Pattern);
        }
        let (scheme, authority) = pattern.split_once("://")?;
        let (host, port) = match authority.rsplit_once(':') {
            Some((host, port)) if !port.ends_with(']') || port.starts_with('[') => (host, Some(port)),
            _ => (authority, None),
        };
        let scheme_valid = scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        let host_valid =
            host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '*' | '[' | ']' | ':'));
        if scheme.is_empty() || !scheme_valid || host.is_empty() || !host_valid {
            return None;
        }
        let host = host.split('*').map(regex::escape).collect::<Vec<_>>().join("[a-z0-9.-]*");
        let port = match port {
            None => String::new(),
            Some("[*]") => r"(:[0-9]{1,5})?".into(),
            Some(port) => {
                let listed = port.strip_prefix('[').and_then(|p| p.strip_suffix(']')).unwrap_or(port);
                let ports: Option<Vec<u16>> = listed.split(',').map(|p| p.trim().parse().ok()).collect();
                let ports: Vec<String> = ports?.iter().map(u16::to_string).collect();
                format!(":({})", ports.join("|"))
            }
        };
        Regex::new(&format!("^{}://{host}{port}$", regex::escape(scheme))).ok().map(Pattern)
    }

    fn matches(&self, origin: &str) -> bool {
        self.0.is_match(origin)
    }
}
