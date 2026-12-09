//! The `ableton` Connector against a stand-in for Live's Remote Script (ADR 0077): a loopback server that speaks the
//! script's lines and records what it was asked.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use pa_adapters::outbound::ableton::{
    AbletonConnector, AbletonLive, AbletonSetup, CONTROL_SURFACE, Places, ScriptState,
};
use pa_application::port::outbound::Connector;
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

struct FakeLive {
    port: u16,
    requests: Arc<Mutex<Vec<Value>>>,
}

/// Newer than any Remote Script a build ships.
const CURRENT_SCRIPT: u64 = 1_000_000;

impl FakeLive {
    async fn start() -> Self {
        Self::with_script(CURRENT_SCRIPT).await
    }

    /// A Live that runs the Remote Script of that version.
    async fn with_script(script: u64) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                let (read, mut write) = stream.into_split();
                let mut line = String::new();
                BufReader::new(read).read_line(&mut line).await.unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                let reply = answer(&request, script);
                seen.lock().push(request);
                write.write_all(format!("{reply}\n").as_bytes()).await.unwrap();
            }
        });
        Self { port, requests }
    }

    /// What changed the set, in order: every request but the pings and the reads.
    fn changes(&self) -> Vec<Value> {
        let reads = ["ping", "library"];
        self.requests
            .lock()
            .iter()
            .filter(|r| !reads.contains(&r["cmd"].as_str().unwrap()))
            .cloned()
            .collect()
    }
}

/// Live's library holds Simpler and Redux by name, but cannot find the one and fails to load the other. It cannot add
/// a track named Stall.
fn answer(request: &Value, script: u64) -> Value {
    let ok = |result: Value| json!({"ok": true, "result": result});
    match request["cmd"].as_str().unwrap() {
        "ping" => ok(json!({"live": "12.0.25", "script": script})),
        "library" => ok(json!({
            "tempo": 120.0,
            "tracks": ["1-MIDI"],
            "instruments": ["Drift", "Simpler"],
            "drums": ["Drum Rack", "909 Core Kit.adg"],
            "audio_effects": ["Reverb", "Saturator", "Compressor", "Redux"],
        })),
        "add_track" if request["name"] == "Stall" => json!({"ok": false, "error": "failed"}),
        "add_track" => {
            let devices: Vec<Value> = request["devices"].as_array().unwrap().iter().map(device).collect();
            ok(json!({"name": request["name"], "devices": devices}))
        }
        _ => ok(json!({})),
    }
}

/// What Live answers for one device of a track. It shows a value its own way, and has no parameter Zzz.
fn device(device: &Value) -> Value {
    match device["path"][1].as_str().unwrap() {
        "Simpler" => return json!({"loaded": false, "error": "not-found"}),
        "Redux" => return json!({"loaded": false, "error": "failed"}),
        _ => {}
    }
    let settings = device["settings"].as_array().cloned().unwrap_or_default();
    let (known, unknown): (Vec<Value>, Vec<Value>) = settings.into_iter().partition(|pair| pair[0] != "Zzz");
    let applied: Vec<Value> = known
        .iter()
        .map(|pair| json!({"asked": pair[0], "parameter": format!("Env 1 {}", pair[0].as_str().unwrap()), "shows": pair[1]}))
        .collect();
    let mut result = json!({"loaded": true, "applied": applied});
    if !unknown.is_empty() {
        result["unknown"] = json!(unknown.iter().map(|pair| pair[0].clone()).collect::<Vec<_>>());
        result["parameters"] = json!(["Env 1 Attack", "LP Freq"]);
    }
    result
}

fn live(port: u16, program: Option<PathBuf>) -> Arc<AbletonLive> {
    let setup = AbletonSetup { program, user_library: None, port };
    Arc::new(AbletonLive::new(setup, true).with_start_wait(Duration::from_millis(50)))
}

/// A port nothing listens on.
async fn closed_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port()
}

const HOUSE: &str = r#"{"tempo":124,"tracks":[
    {"name":"Drums","instrument":"909 core kit","effects":["Saturator","Compressor"]},
    {"name":"Bass","instrument":"Drift"}]}"#;

#[tokio::test]
async fn the_library_lists_what_live_can_load_the_open_set_and_how_to_design_a_set_without_a_template() {
    let fake = FakeLive::start().await;
    let connector = AbletonConnector::new(live(fake.port, None));

    let text = connector.call("library", "{}").await.unwrap();

    assert!(text.starts_with("Live 12.0.25 answers.\nThe open set: 120 BPM, 1 tracks (1-MIDI)."), "{text}");
    assert!(text.contains("Instruments: Drift, Simpler"));
    assert!(text.contains("Drum kits, each the instrument of a drum track: Drum Rack, 909 Core Kit\n"));
    assert!(text.contains("Audio effects: Reverb, Saturator, Compressor, Redux"));
    assert!(text.contains("Design the set yourself, for what the user asked: there is no template"));
    assert!(!text.contains("House") && !text.contains("BPM:"), "no fixed plan for a kind of music: {text}");
    assert!(
        text.ends_with("call ableton_prepare once they want a plan."),
        "it ends with the next step: the Approval of ableton_prepare"
    );
    assert!(fake.changes().is_empty(), "a Lookup changes nothing");
}

#[tokio::test]
async fn the_editor_of_a_plan_offers_the_names_of_the_library_and_the_limits_and_changes_nothing() {
    let fake = FakeLive::start().await;
    let connector = AbletonConnector::new(live(fake.port, None));
    assert!(connector.tools().iter().any(|t| t.name == "prepare" && t.editable));
    assert!(connector.tools().iter().any(|t| t.name == "library" && !t.editable));

    let editor: serde_json::Value =
        serde_json::from_str(&connector.editor("prepare").await.unwrap()).unwrap();

    assert_eq!(editor["kind"], "ableton-set");
    assert_eq!(editor["live"], true);
    assert_eq!(editor["instruments"], serde_json::json!(["Drift", "Simpler"]));
    assert_eq!(editor["drums"], serde_json::json!(["Drum Rack", "909 Core Kit"]), "kits without .adg");
    assert_eq!(editor["effects"], serde_json::json!(["Reverb", "Saturator", "Compressor", "Redux"]));
    assert_eq!((editor["maxTracks"].as_u64(), editor["maxEffects"].as_u64()), (Some(8), Some(4)));
    assert!(connector.editor("library").await.is_none());
    assert!(fake.changes().is_empty());

    let offline = AbletonConnector::new(live(closed_port().await, None));
    let editor: serde_json::Value = serde_json::from_str(&offline.editor("prepare").await.unwrap()).unwrap();
    assert_eq!(
        (editor["live"].clone(), editor["instruments"].clone()),
        (serde_json::json!(false), serde_json::json!([]))
    );
}

#[tokio::test]
async fn while_live_does_not_answer_the_library_is_the_devices_that_come_with_live_and_nothing_is_started() {
    let connector = AbletonConnector::new(live(closed_port().await, None));

    let text = connector.call("library", "{}").await.unwrap();

    assert!(text.starts_with("Live does not answer"));
    assert!(text.contains("Instruments: Drift, Operator,"));
    assert!(text.contains("Design the set yourself"));
    assert!(text.contains("call ableton_prepare now, with your plan as its arguments"));
}

#[tokio::test]
async fn prepare_sets_the_tempo_and_adds_each_track_with_its_instrument_then_its_effects_and_names_no_track_of_the_set()
 {
    let fake = FakeLive::start().await;
    let connector = AbletonConnector::new(live(fake.port, None));

    let result = connector.call("prepare", HOUSE).await.unwrap();

    assert_eq!(
        fake.changes(),
        [
            json!({"cmd": "set_tempo", "bpm": 124.0}),
            json!({"cmd": "add_track", "name": "Drums", "devices": [
                {"path": ["drums", "909 Core Kit.adg"]},
                {"path": ["audio_effects", "Saturator"]},
                {"path": ["audio_effects", "Compressor"]},
            ]}),
            json!({"cmd": "add_track", "name": "Bass", "devices": [{"path": ["instruments", "Drift"]}]}),
        ]
    );
    assert_eq!(
        result,
        "Live was running. Added to the open set: tempo 124 BPM; track Drums (909 core kit, Saturator, Compressor); track Bass (Drift)."
    );
}

#[tokio::test]
async fn prepare_sets_the_parameters_of_each_device_it_loads_and_says_what_live_shows_and_what_it_has_not() {
    let fake = FakeLive::start().await;
    let connector = AbletonConnector::new(live(fake.port, None));
    let plan = r#"{"tracks":[{"name":"Bass",
        "instrument":{"name":"Drift","settings":{"Attack":"5 ms","Zzz":"1"}},
        "effects":[{"name":"Reverb","settings":{"Decay":2}},"Saturator"]}]}"#;

    let result = connector.call("prepare", plan).await.unwrap();

    let loads = fake.changes()[0]["devices"].clone();
    assert_eq!(loads[0]["settings"], json!([["Attack", "5 ms"], ["Zzz", "1"]]));
    assert_eq!(loads[1]["settings"], json!([["Decay", "2"]]), "a number is sent as its text");
    assert!(loads[2].get("settings").is_none(), "a device without settings keeps Live's");
    assert_eq!(
        result,
        "Live was running. Added to the open set: track Bass (Drift: Env 1 Attack 5 ms; Reverb: Env 1 Decay 2; Saturator). Not set: Zzz on Drift of Bass, which has Env 1 Attack, LP Freq."
    );
    let shown = connector.preview("prepare", plan).unwrap().unwrap();
    assert!(
        shown.contains("+ Bass: Drift (Attack 5 ms, Zzz 1), then Reverb (Decay 2), Saturator"),
        "{shown}"
    );
}

#[tokio::test]
async fn a_device_the_library_does_not_hold_or_live_cannot_load_is_left_out_and_the_result_says_so() {
    let fake = FakeLive::start().await;
    let connector = AbletonConnector::new(live(fake.port, None));
    let plan = r#"{"tracks":[{"name":"Keys","instrument":"Wavetable","effects":["Reverb","Redux"]},
        {"name":"Sample","instrument":"Simpler"}]}"#;

    let result = connector.call("prepare", plan).await.unwrap();

    assert_eq!(
        result,
        "Live was running. Added to the open set: track Keys (Reverb); track Sample (empty). Left out, because Live's library does not hold them: Wavetable on Keys; Simpler on Sample. Live could not load: Redux on Keys."
    );
    assert!(
        !fake.changes().iter().any(|r| r.to_string().contains("Wavetable")),
        "nothing is asked for an unknown name"
    );
}

#[tokio::test]
async fn a_plan_that_stops_midway_says_what_is_in_the_set_by_then_and_which_track_is_in_doubt() {
    let fake = FakeLive::start().await;
    let connector = AbletonConnector::new(live(fake.port, None));
    let plan = r#"{"tempo":90,"tracks":[{"name":"Keys","instrument":"Wavetable","effects":["Reverb"]},
        {"name":"Stall","instrument":"Drift"},{"name":"Bass","instrument":"Drift"}]}"#;

    let error = connector.call("prepare", plan).await.unwrap_err();

    assert_eq!(
        error.0,
        "Live could not do a step of the plan. Added before that: tempo 90 BPM; track Keys (Reverb). Left out, because Live's library does not hold them: Wavetable on Keys. The track Stall may or may not be in the set, and nothing after it was added."
    );
    assert!(
        !fake.changes().iter().any(|r| r["name"] == "Bass"),
        "it does not go on after a step that failed"
    );
}

#[tokio::test]
async fn a_live_that_still_runs_an_older_remote_script_is_asked_nothing_and_the_user_is_told_to_start_it_again()
 {
    let fake = FakeLive::with_script(0).await;
    let live = live(fake.port, None);
    let connector = AbletonConnector::new(live.clone());

    assert!(live.answers().await.unwrap().script_outdated);
    for (tool, arguments) in [("prepare", HOUSE), ("library", "{}")] {
        let error = connector.call(tool, arguments).await.unwrap_err();
        assert!(error.0.contains("older Remote Script") && error.0.contains("start it again"), "{}", error.0);
    }
    let editor: Value = serde_json::from_str(&connector.editor("prepare").await.unwrap()).unwrap();
    assert_eq!(editor["live"], false);
    assert!(fake.requests.lock().iter().all(|r| r["cmd"] == "ping"), "only pings reach an older script");

    let current = FakeLive::start().await;
    assert!(!self::live(current.port, None).answers().await.unwrap().script_outdated);
}

#[tokio::test]
async fn the_first_answer_of_live_is_told_once_whoever_asked_and_again_after_it_is_forgotten() {
    let fake = FakeLive::start().await;
    let live = live(fake.port, None);
    let told = Arc::new(Mutex::new(0));
    let count = told.clone();
    live.on_first_answer(Box::new(move || *count.lock() += 1));
    let connector = AbletonConnector::new(live.clone());

    assert_eq!(*told.lock(), 0);
    connector.call("library", "{}").await.unwrap();
    connector.call("library", "{}").await.unwrap();
    assert_eq!(*told.lock(), 1);

    live.forget_answer();
    live.answers().await.unwrap();
    assert_eq!(*told.lock(), 2);
}

#[tokio::test]
async fn the_approval_shows_the_plan_and_a_plan_that_breaks_a_limit_is_refused_before_the_user_is_asked() {
    let connector = AbletonConnector::new(live(closed_port().await, None));

    let shown = connector.preview("prepare", HOUSE).unwrap().unwrap();
    assert!(shown.contains("+ Drums: 909 core kit, then Saturator, Compressor"));
    assert_eq!(connector.preview("library", "{}").unwrap(), None);

    for bad in [
        r#"{"tracks":[]}"#,
        r#"{"tempo":"fast","tracks":[{"name":"A","instrument":"Drift"}]}"#,
        r#"{"tracks":[{"name":"A"}]}"#,
        r#"{"tracks":[{"name":"A","instrument":"Drift","effects":"Reverb"}]}"#,
        r#"{"tracks":[{"name":"A","instrument":{"name":"Drift","settings":["Attack"]}}]}"#,
        r#"{"tracks":[{"name":"A","instrument":{"name":"Drift","settings":{"Attack":true}}}]}"#,
        r#"{"tracks":[{"name":"A","instrument":{"settings":{}}}]}"#,
        r#"{"tracks":[{"name":"A","instrument":"Drift","{effects":["Reverb"]}]}"#,
        r#"{"tracks":[{"name":"A","instrument":{"name":"Drift","setting":{}}}]}"#,
        r#"{"tracks":[{"name":"A","instrument":"Drift"}],"clips":[]}"#,
        r#"{"tempo":5,"tracks":[{"name":"A","instrument":"Drift"}]}"#,
    ] {
        assert!(connector.preview("prepare", bad).is_err(), "{bad}");
    }
}

#[tokio::test]
async fn prepare_changes_nothing_when_live_does_not_answer_and_cannot_be_started() {
    let unknown = AbletonConnector::new(live(closed_port().await, None));
    let error = unknown.call("prepare", HOUSE).await.unwrap_err();
    assert!(error.0.starts_with("Live is not running, and its program was not found"), "{}", error.0);

    let missing = AbletonConnector::new(live(closed_port().await, Some("no-such-program-here".into())));
    let error = missing.call("prepare", HOUSE).await.unwrap_err();
    assert!(error.0.starts_with("Live is not running"), "{}", error.0);
}

#[tokio::test]
async fn the_connector_is_within_custody_offers_its_act_once_and_is_off_with_the_switch() {
    let live = live(closed_port().await, None);
    let connector = AbletonConnector::new(live.clone());

    assert!(connector.within_custody() && connector.enabled());
    let tools = connector.tools();
    let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
    assert_eq!(names, ["library", "prepare"]);
    assert_eq!(tools[1].choices, [pa_domain::connector::ApprovalChoice::Once]);

    live.set_on(false);
    assert!(!connector.enabled());
}

#[test]
fn the_remote_script_is_installed_into_the_user_library_replaced_when_older_and_removed() {
    let library = tempfile::tempdir().unwrap();
    let setup = AbletonSetup { program: None, user_library: Some(library.path().into()), port: 1 };
    let live = AbletonLive::new(setup, false);
    let file = library.path().join("Remote Scripts").join(CONTROL_SURFACE).join("__init__.py");

    assert_eq!(live.script(), ScriptState::Missing);
    live.install_script().unwrap();
    assert_eq!(live.script(), ScriptState::Current);
    assert!(std::fs::read_to_string(&file).unwrap().contains("HOST = \"127.0.0.1\""));

    std::fs::write(&file, "# an older script").unwrap();
    assert_eq!(live.script(), ScriptState::Outdated);
    live.install_script().unwrap();
    assert_eq!(live.script(), ScriptState::Current);

    live.remove_script().unwrap();
    assert_eq!(live.script(), ScriptState::Missing);
    assert!(!file.parent().unwrap().exists());

    let nowhere = AbletonLive::new(AbletonSetup { program: None, user_library: None, port: 1 }, false);
    assert!(nowhere.install_script().is_err());
}

#[test]
fn live_is_found_where_its_installer_puts_it_the_newest_by_its_number_and_a_configured_path_wins() {
    let root = tempfile::tempdir().unwrap();
    let program = |edition: &str| {
        let folder = root.path().join("ProgramData").join("Ableton").join(edition).join("Program");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(format!("Ableton {edition}.exe"));
        std::fs::write(&file, "").unwrap();
        file
    };
    program("Live 11 Trial");
    program("Live 9 Suite");
    let standard = program("Live 12 Standard");
    program("Live 12 Trial");
    let library = root.path().join("home").join("Documents").join("Ableton").join("User Library");
    std::fs::create_dir_all(&library).unwrap();
    let places = Places {
        home: Some(root.path().join("home")),
        program_data: Some(root.path().join("ProgramData")),
        applications: None,
    };

    let found = AbletonSetup::find("", "", &places);
    assert_eq!(found.program, Some(standard));
    assert_eq!(found.user_library, Some(library));

    let configured = AbletonSetup::find("/opt/live", " /music/library ", &places);
    assert_eq!(configured.program, Some("/opt/live".into()));
    assert_eq!(configured.user_library, Some("/music/library".into()));

    let nothing = AbletonSetup::find("", "", &Places::default());
    assert_eq!((nothing.program, nothing.user_library), (None, None));
}
