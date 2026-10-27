use std::collections::HashMap;
use std::net::IpAddr;

use pa_app::config::{Config, Environment};

struct Vars(HashMap<&'static str, &'static str>);

impl Environment for Vars {
    fn var(&self, name: &str) -> Option<String> {
        self.0.get(name).map(|v| v.to_string())
    }
}

fn none() -> Vars {
    Vars(HashMap::new())
}

const EXAMPLE: &str = include_str!("../../../config.example.toml");

fn is_loopback(url: &str) -> bool {
    let host = url.split("://").nth(1).and_then(|rest| rest.split(['/', ':']).next()).unwrap_or_default();
    host == "localhost" || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[test]
fn the_example_file_is_the_defaults() {
    assert_eq!(Config::parse(EXAMPLE).unwrap(), Config::default());
}

#[test]
fn the_backend_listens_on_loopback_by_default() {
    assert!(Config::default().server.host.is_loopback());
}

#[test]
fn every_model_base_url_of_the_defaults_points_at_this_machine() {
    let config = Config::default();
    assert!(is_loopback(&config.inference.base_url));
    assert!(is_loopback(&config.inference.embedding_base_url));
    assert!(!is_loopback("http://gpu_box:8000"));
}

#[test]
fn the_environment_overrides_the_file_and_carries_the_api_key() {
    let vars = Vars(HashMap::from([
        ("PA_PORT", "9000"),
        ("PA_DB_PATH", "/tmp/x.db"),
        ("PA_ENGINE", "omlx"),
        ("PA_MODEL_URL", "http://127.0.0.1:9100"),
        ("OMLX_API_KEY", "s3cret"),
    ]));
    let mut config = Config::default();
    let loaded = {
        let path = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(path.path(), "[server]\nport = 8081\n").unwrap();
        let mut vars = Vars(vars.0.clone());
        vars.0.insert("PA_CONFIG", Box::leak(path.path().display().to_string().into_boxed_str()));
        Config::load(&vars).unwrap()
    };
    config.server.port = 9000;
    config.database.path = "/tmp/x.db".into();
    config.inference.engine = "omlx".into();
    config.inference.base_url = "http://127.0.0.1:9100".into();

    assert_eq!(loaded, config);
    let server = loaded.model_server(&vars).unwrap();
    assert_eq!(server.api_key.as_deref(), Some("s3cret"));
}

#[test]
fn an_unknown_engine_a_bad_zone_or_a_budget_without_room_stops_the_start() {
    let mut config = Config::default();
    config.inference.engine = "gpt".into();
    assert!(config.model_server(&none()).is_err());

    let mut config = Config::default();
    config.place.zone = "Europe/Atlantis".into();
    assert!(config.settings().is_err());

    let mut config = Config::default();
    config.context.window = 1_000;
    assert!(config.settings().is_err());

    assert!(Config::parse("[server]\nprot = 1\n").is_err());
    assert!(Config::default().settings().is_ok());
}
