use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;

use pa_app::config::{Config, Encryption, Environment};
use pa_domain::vault::VaultChoice;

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
fn the_mail_assist_defaults_are_the_ones_of_the_decision() {
    let m = Config::parse(EXAMPLE).unwrap().settings().unwrap().mail_assist;
    assert_eq!((m.summary.cap, m.summary.ttl_days), (500, 14));
    assert_eq!((m.verdict.cap, m.verdict.ttl_days), (2000, 30));
    assert_eq!((m.draft.cap, m.draft.ttl_days), (100, 60));
    assert_eq!(
        (m.prefetch, m.wake_minutes, m.sweep_every_hours, m.prefetch_every_hours, m.prefetch_max_mails),
        (false, 15, 6, 1, 25)
    );
    assert!(!m.summarize_on_open);
}

#[test]
fn the_mail_inbox_run_is_off_by_default_and_takes_twenty_mails() {
    let r = Config::parse(EXAMPLE).unwrap().settings().unwrap().mail_inbox_run;
    assert_eq!((r.enabled, r.max_mails, r.hours, r.use_notes), (false, 20, vec![8], false));
}

#[test]
fn the_mail_inbox_run_hours_are_one_to_twenty_four_different_hours_of_the_day() {
    let with =
        |hours: &str| Config::parse(&format!("[mail_inbox_run]\nhours = {hours}\n")).unwrap().settings();
    assert_eq!(with("[6, 12, 18]").unwrap().mail_inbox_run.hours, vec![6, 12, 18]);
    for bad in ["[]", "[8, 8]", "[24]"] {
        assert!(with(bad).is_err(), "{bad}");
    }
}

#[test]
fn rounds_are_off_by_default_with_the_defaults_of_the_decision() {
    let r = Config::parse(EXAMPLE).unwrap().settings().unwrap().rounds;
    assert!(!r.enabled);
    assert!(r.developments);
    assert_eq!(
        (
            r.interval_minutes,
            r.idle_minutes,
            r.quiet_start,
            r.quiet_end,
            r.max_round_seconds,
            r.lookback_hours
        ),
        (60, 5, 22, 8, 120, 24)
    );
    assert_eq!(
        (r.sources.vault, r.sources.note_tasks, r.sources.calendar, r.sources.mail),
        (true, true, true, false)
    );
    let on = Config::parse("[rounds]\nenabled = true\nsources = { note_tasks = false, mail = true }")
        .unwrap()
        .settings()
        .unwrap();
    let s = on.rounds.sources;
    assert_eq!(
        (on.rounds.enabled, s.vault, s.note_tasks, s.calendar, s.mail),
        (true, true, false, true, true)
    );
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
    assert!(is_loopback(&config.transcription.base_url));
    assert!(!is_loopback("http://gpu_box:8000"));
}

#[test]
fn the_environment_overrides_the_file_and_carries_the_api_key() {
    let vars = Vars(HashMap::from([
        ("PA_PORT", "9000"),
        ("PA_DB_PATH", "/tmp/x.db"),
        ("PA_ENGINE", "omlx"),
        ("PA_MODEL_URL", "http://127.0.0.1:9100"),
        ("PA_MODEL", "Qwen3.8-27B-4bit"),
        ("PA_EMBEDDING_MODEL", "Qwen3-Embedding-0.6B-8bit"),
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
    config.inference.model = Some("Qwen3.8-27B-4bit".into());
    config.inference.embedding_model = Some("Qwen3-Embedding-0.6B-8bit".into());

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

#[test]
fn the_notebook_folder_defaults_to_vaults_assistant_on_unix_home_expands_and_blank_is_off() {
    #[cfg(unix)]
    {
        let with_home = Vars(HashMap::from([("HOME", "/home/me")]));
        assert_eq!(Config::default().notebook_folder(&with_home), Some("/home/me/vaults/assistant".into()));
        assert_eq!(Config::default().notebook_folder(&none()), None);
    }
    #[cfg(not(unix))]
    assert_eq!(Config::default().notebook_folder(&none()), None);

    let vars = Vars(HashMap::from([("NOTEBOOK_PATH", "~/vault"), ("HOME", "/home/me")]));
    let config = Config::load(&vars).unwrap();
    assert_eq!(config.notebook_folder(&vars), Some("/home/me/vault".into()));

    let blank_env = Vars(HashMap::from([("NOTEBOOK_PATH", "")]));
    let config = Config::load(&blank_env).unwrap();
    assert_eq!(config.notebook_folder(&blank_env), None);

    let file = Config::parse("[notebook]\npath = \"\"\n").unwrap();
    assert_eq!(file.notebook_folder(&none()), None);

    let file = Config::parse("[notebook]\npath = \"/srv/vault\"\n").unwrap();
    assert_eq!(file.notebook_folder(&none()), Some("/srv/vault".into()));
}

#[test]
fn the_calendar_address_comes_from_the_environment_only() {
    assert!(Config::parse("[calendar]\nics_url = \"https://x\"\n").is_err());
    let vars = Vars(HashMap::from([("CALENDAR_ICS_URL", "https://calendar.example.com/secret.ics")]));
    let config = Config::load(&vars).unwrap();
    assert_eq!(config.calendar.ics_url, "https://calendar.example.com/secret.ics");
    assert_eq!(config.settings().unwrap().calendar_days, 7);
}

#[test]
fn the_gmail_connector_is_off_by_default_and_once_on_needs_its_program_and_every_credential() {
    assert_eq!(Config::default().gmail_environment(&none()).unwrap(), None);

    let dir = tempfile::TempDir::new().unwrap();
    let program = dir.path().join("connector-gmail");
    let mut config = Config::default();
    config.connectors.gmail.enabled = true;
    config.connectors.gmail.command = Some(program.clone());
    assert!(config.gmail_environment(&none()).unwrap_err().to_string().contains("not installed"));

    std::fs::write(&program, "").unwrap();
    let partial = Vars(HashMap::from([("GMAIL_CLIENT_ID", "id")]));
    let missing = config.gmail_environment(&partial).unwrap_err().to_string();
    assert!(missing.contains("GMAIL_CLIENT_SECRET") && missing.contains("GMAIL_REFRESH_TOKEN"));

    let full = Vars(HashMap::from([
        ("GMAIL_CLIENT_ID", "id"),
        ("GMAIL_CLIENT_SECRET", "secret"),
        ("GMAIL_REFRESH_TOKEN", "token"),
        ("LLAMA_API_KEY", "not for the connector"),
        ("JAVA_HOME", "/opt/jdk"),
    ]));
    let variables = config.gmail_environment(&full).unwrap().unwrap();
    assert_eq!(variables["GMAIL_REFRESH_TOKEN"], "token");
    assert_eq!(variables["PATH"], "/usr/bin:/bin");
    assert!(!variables.contains_key("LLAMA_API_KEY"));
    assert!(!variables.contains_key("JAVA_HOME"));
}

#[test]
fn the_gmail_connector_program_is_by_default_the_one_the_workspace_builds_next_to_the_backend() {
    let here = std::env::current_exe().unwrap();

    let program = Config::default().connectors.gmail.program();

    assert_eq!(program, here.parent().unwrap().join("connector-gmail"));
    let configured = Config::parse("[connectors.gmail]\ncommand = \"/opt/connector-gmail\"\n").unwrap();
    assert_eq!(configured.connectors.gmail.program(), PathBuf::from("/opt/connector-gmail"));
}

#[test]
fn the_database_is_plain_by_default_and_the_environment_turns_encryption_on() {
    assert_eq!(Config::default().database.encryption, Encryption::Off);

    let vars = Vars(HashMap::from([
        ("PA_DB_ENCRYPTION", "key-file"),
        ("PA_DB_KEY_FILE", "~/.config/personal-assistant/database.key"),
        ("HOME", "/home/me"),
    ]));
    let config = Config::load(&vars).unwrap();
    assert_eq!(config.database.encryption, Encryption::KeyFile);
    assert_eq!(
        config.key_file(&vars).unwrap(),
        PathBuf::from("/home/me/.config/personal-assistant/database.key")
    );

    let keychain = Vars(HashMap::from([("PA_DB_ENCRYPTION", "keychain")]));
    assert_eq!(Config::load(&keychain).unwrap().database.encryption, Encryption::Keychain);
    let file = Config::parse("[database]\nencryption = \"keychain\"\n").unwrap();
    assert_eq!(file.database.encryption, Encryption::Keychain);

    assert!(Config::load(&Vars(HashMap::from([("PA_DB_ENCRYPTION", "yes")]))).is_err());
    assert!(Config::parse("[database]\nencryption = \"aes\"\n").is_err());
    assert!(Config::default().key_file(&none()).is_err());
}

#[test]
fn the_environment_names_the_transcription_server() {
    let vars = Vars(HashMap::from([("PA_TRANSCRIPTION_URL", "http://127.0.0.1:8012")]));
    let path = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(path.path(), "[transcription]\nlanguage = \"nl\"\n").unwrap();
    let file = path.path().to_str().unwrap().to_string();
    let vars = Vars(
        vars.0.into_iter().chain([("PA_CONFIG", Box::leak(file.into_boxed_str()) as &'static str)]).collect(),
    );

    let config = Config::load(&vars).unwrap();

    assert_eq!(config.transcription.base_url, "http://127.0.0.1:8012");
    assert_eq!(config.transcription.language, "nl");
}

#[test]
fn web_search_is_off_by_default_and_once_on_reads_its_searxng_address_from_the_environment() {
    assert_eq!(Config::default().web_search_url(), None);
    let on = Vars(HashMap::from([("PA_WEB_SEARCH_ENABLED", "true")]));
    assert_eq!(Config::load(&on).unwrap().web_search_url(), Some("http://127.0.0.1:8888"));
    let moved =
        Vars(HashMap::from([("PA_WEB_SEARCH_ENABLED", "true"), ("PA_SEARXNG_URL", "http://127.0.0.1:9999")]));
    assert_eq!(Config::load(&moved).unwrap().web_search_url(), Some("http://127.0.0.1:9999"));
}

#[test]
fn the_vault_is_off_by_default_and_the_environment_names_its_folder() {
    assert_eq!(Config::default().vault_choice(), None);
    assert_eq!(Config::default().settings().unwrap().vault, None);
    let on = Vars(HashMap::from([("PA_VAULT_PATH", "~/vaults/me")]));
    let config = Config::load(&on).unwrap();
    assert_eq!(config.vault_choice(), Some(VaultChoice::new("~/vaults/me", Some("Assistant"))));
    assert_eq!(config.settings().unwrap().vault, config.vault_choice());
    let file = Config::parse("[vault]\npath = \"/notes\"\nwritable_folder = \"Claude\"\n").unwrap();
    assert_eq!(
        file.vault_choice(),
        Some(VaultChoice { path: "/notes".into(), writable_folder: "Claude".into() })
    );
}

#[test]
fn a_mail_assist_kind_table_requires_both_cap_and_ttl_days() {
    assert!(Config::parse("[mail_assist]\nsummary = { cap = 100 }\n").is_err());
    assert!(Config::parse("[mail_assist]\nsummary = { ttl_days = 7 }\n").is_err());
    assert!(Config::parse("[mail_assist]\nsummary = { cap = 100, ttl_days = 7 }\n").is_ok());
}

#[test]
fn the_todoist_token_is_in_no_configuration_and_the_address_is_fixed() {
    assert!(Config::parse("[connectors.todoist]\ntoken = \"x\"\n").is_err());
    let config = Config::default();
    assert_eq!(config.connectors.todoist.url, "https://api.todoist.com");
    assert!(config.secrets(&none()).iter().all(|s| !s.source.contains("TODOIST")));
    let fixed = config.fixed(&none());
    assert!(fixed.contains(&("connectors.todoist.url", Some("https://api.todoist.com".to_string()))));
}

#[test]
fn jira_is_shipped_only_with_an_address_and_an_email_and_the_client_is_shown_the_address_alone() {
    let shown = |config: &Config| format!("{:?}", config.fixed(&none()));
    let load = |vars: &[(&'static str, &'static str)]| {
        Config::load(&Vars(vars.iter().copied().collect::<HashMap<_, _>>())).unwrap()
    };
    let (url, email) = (("PA_JIRA_URL", "https://acme.example"), ("PA_JIRA_EMAIL", "me@acme.example"));
    assert!(Config::parse("[connectors.jira]\ntoken = \"x\"\n").is_err());
    for off in [load(&[]), load(&[url]), load(&[email]), load(&[url, email, ("PA_DEMO", "true")])] {
        assert!(!shown(&off).contains("connectors.jira"));
    }

    let on = shown(&load(&[url, email]));

    assert!(on.contains("https://acme.example") && !on.contains("me@acme.example"), "{on}");
}

#[test]
fn the_makefile_hands_over_the_models_the_user_can_download() {
    assert_eq!(Config::model_catalog(&none()).unwrap(), None);

    let entries = "gemma|unsloth/gemma-GGUF|16.9 GB|Q4/a.gguf mmproj.gguf|The default.|Mac with 32 GB; qwen|mlx/qwen|16.1 GB| ||;";
    let environment = Vars(HashMap::from([("PA_MODEL_DIR", "/models"), ("PA_MODEL_CATALOG", entries)]));
    let (dir, models) = Config::model_catalog(&environment).unwrap().unwrap();
    assert_eq!(dir, std::path::PathBuf::from("/models"));
    assert_eq!((models[0].name.as_str(), models[0].size.as_str()), ("gemma", "16.9 GB"));
    assert_eq!((models[0].note.as_str(), models[0].fits.as_str()), ("The default.", "Mac with 32 GB"));
    assert_eq!(models[0].files, ["Q4/a.gguf", "mmproj.gguf"]);
    assert_eq!((models[1].repo.as_str(), models[1].files.len()), ("mlx/qwen", 0));

    let broken = Vars(HashMap::from([("PA_MODEL_DIR", "/models"), ("PA_MODEL_CATALOG", "gemma")]));
    assert!(Config::model_catalog(&broken).is_err());
}

#[test]
fn the_hugging_face_login_is_looked_up_where_the_hf_program_keeps_it() {
    let file = |vars: &[(&'static str, &'static str)]| {
        pa_app::config::hub_token(&Vars(vars.iter().copied().collect())).file.unwrap()
    };
    assert_eq!(file(&[("HOME", "/h")]), PathBuf::from("/h/.cache/huggingface/token"));
    assert_eq!(file(&[("HOME", "/h"), ("HF_HOME", "/hf")]), PathBuf::from("/hf/token"));
    let token = pa_app::config::hub_token(&Vars(HashMap::from([("HF_TOKEN", "hf_abc")])));
    assert_eq!((token.value.as_deref(), token.file), (Some("hf_abc"), None));
}
