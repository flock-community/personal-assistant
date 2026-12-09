//! Preparing a set in Ableton Live (ADR 0077): the Set plan the model writes, checked before the user is asked, the
//! text the Approval shows for it, and the brief the model designs the set from.

use std::fmt::Write as _;

pub const MAX_TRACKS: usize = 8;
pub const MAX_EFFECTS: usize = 4;
pub const MAX_NAME_CHARS: usize = 40;
pub const MAX_SETTINGS: usize = 8;
/// A value as Live shows it, such as `1.2 s`, `-18 dB` or `Highpass`.
pub const MAX_VALUE_CHARS: usize = 24;
/// The tempos Live takes, in beats a minute.
pub const MIN_TEMPO: f64 = 20.0;
pub const MAX_TEMPO: f64 = 999.0;

/// A parameter of a device and the value it is set to, both as Live shows them on the device: `Attack` and `5 ms`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub parameter: String,
    pub value: String,
}

/// A device by the name Live's library lists it under, with the settings it gets once it is loaded. The settings have
/// no order: the arguments carry them by parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevicePlan {
    pub name: String,
    pub settings: Vec<Setting>,
}

impl DevicePlan {
    /// A device with the settings Live gives it.
    pub fn plain(name: impl Into<String>) -> Self {
        Self { name: name.into(), settings: Vec::new() }
    }

    /// `Reverb (Decay Time 2.4 s, Dry/Wet 25 %)`, or the name alone.
    pub fn describe(&self) -> String {
        if self.settings.is_empty() {
            return self.name.clone();
        }
        let settings: Vec<String> =
            self.settings.iter().map(|setting| format!("{} {}", setting.parameter, setting.value)).collect();
        format!("{} ({})", self.name, settings.join(", "))
    }
}

/// One track of a Set plan: its name, the instrument it gets, and the effects after it, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackPlan {
    pub name: String,
    pub instrument: DevicePlan,
    pub effects: Vec<DevicePlan>,
}

/// What the assistant adds to the set that is open in Live. It names nothing to remove.
#[derive(Clone, Debug, PartialEq)]
pub struct SetPlan {
    pub tempo: Option<f64>,
    pub tracks: Vec<TrackPlan>,
}

fn name_is_valid(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= MAX_NAME_CHARS
        && !trimmed.chars().any(|c| c.is_control() || c == '/' || c == '\\')
}

/// A parameter may have a slash, as in Dry/Wet; it names no path.
fn setting_is_valid(setting: &Setting) -> bool {
    let fits = |text: &str, max: usize| {
        let trimmed = text.trim();
        !trimmed.is_empty() && trimmed.chars().count() <= max && !trimmed.chars().any(char::is_control)
    };
    fits(&setting.parameter, MAX_NAME_CHARS) && fits(&setting.value, MAX_VALUE_CHARS)
}

/// The device with its name and settings trimmed, or why it is refused.
fn checked_device(device: &DevicePlan) -> Result<DevicePlan, String> {
    if device.settings.len() > MAX_SETTINGS {
        return Err(format!("A device has at most {MAX_SETTINGS} settings."));
    }
    if !device.settings.iter().all(setting_is_valid) {
        return Err(format!(
            "Each setting names a parameter and a value, at most {MAX_NAME_CHARS} and {MAX_VALUE_CHARS} characters."
        ));
    }
    Ok(DevicePlan {
        name: device.name.trim().into(),
        settings: device
            .settings
            .iter()
            .map(|setting| Setting {
                parameter: setting.parameter.trim().into(),
                value: setting.value.trim().into(),
            })
            .collect(),
    })
}

impl SetPlan {
    /// The plan with its names trimmed, or why it is refused, as a sentence for the model.
    pub fn checked(tempo: Option<f64>, tracks: Vec<TrackPlan>) -> Result<Self, String> {
        if tempo.is_some_and(|bpm| !(MIN_TEMPO..=MAX_TEMPO).contains(&bpm)) {
            return Err(format!(
                "The tempo must be from {} to {} BPM.",
                tempo_text(MIN_TEMPO),
                tempo_text(MAX_TEMPO)
            ));
        }
        if tracks.is_empty() {
            return Err("The plan has no tracks.".into());
        }
        if tracks.len() > MAX_TRACKS {
            return Err(format!("A plan has at most {MAX_TRACKS} tracks."));
        }
        let mut checked = Vec::with_capacity(tracks.len());
        for track in tracks {
            if track.effects.len() > MAX_EFFECTS {
                return Err(format!("A track has at most {MAX_EFFECTS} effects."));
            }
            let names = [&track.name, &track.instrument.name]
                .into_iter()
                .chain(track.effects.iter().map(|effect| &effect.name));
            if !names.into_iter().all(|name| name_is_valid(name)) {
                return Err(format!(
                    "Each track needs a name and an instrument, and every name is at most {MAX_NAME_CHARS} characters without a slash."
                ));
            }
            checked.push(TrackPlan {
                name: track.name.trim().into(),
                instrument: checked_device(&track.instrument)?,
                effects: track.effects.iter().map(checked_device).collect::<Result<_, _>>()?,
            });
        }
        Ok(Self { tempo, tracks: checked })
    }

    /// What the user reads before they approve the plan. A line for each thing that is added starts with `+`.
    pub fn describe(&self) -> String {
        let mut text = String::from("Adds to the set that is open in Live. Nothing in it is removed.\n");
        if let Some(tempo) = self.tempo {
            let _ = writeln!(text, "Tempo: {} BPM, in place of the set's tempo", tempo_text(tempo));
        }
        for track in &self.tracks {
            let _ = write!(text, "+ {}: {}", track.name, track.instrument.describe());
            if !track.effects.is_empty() {
                let effects: Vec<String> = track.effects.iter().map(DevicePlan::describe).collect();
                let _ = write!(text, ", then {}", effects.join(", "));
            }
            text.push('\n');
        }
        text.trim_end().to_string()
    }
}

/// A tempo without a needless fraction: 124, or 87.5.
pub fn tempo_text(tempo: f64) -> String {
    if tempo.fract() == 0.0 { format!("{tempo:.0}") } else { format!("{tempo:.1}") }
}

/// How the model designs a set from what the user asked for, with no fixed plan to start from. It names roles, not
/// devices: the devices come from the library the model was given.
pub const DESIGN_BRIEF: &str = "Design the set yourself, for what the user asked: there is no template to start from. Choose a tempo that fits the style and the mood. Choose 3 to 6 tracks that each play a part of the music, such as rhythm, low end, harmony, a lead or a texture, and name each for its part. Give each track the instrument or drum kit that best fits the sound the user is after, and the audio effects that shape it, in the order a producer would chain them. Give the instrument and each effect a few settings that shape that sound, such as the envelope of a synth (Attack, Decay, Sustain, Release), its filter (Filter Freq, Resonance), the Decay Time and Dry/Wet of a reverb, or the Threshold, Ratio, Attack and Release of a compressor: name each parameter as Live shows it on the device, with a value and its unit, such as 5 ms, 1.2 s, 800 Hz, -18 dB or 30 %. Use only names from the lists you were given, each exactly as listed with nothing added, such as Compressor and not Sidechain (via Compressor), and pick different devices when the user wants something unusual.";

#[cfg(test)]
mod tests {
    use super::*;

    fn track(name: &str, instrument: &str, effects: &[&str]) -> TrackPlan {
        TrackPlan {
            name: name.into(),
            instrument: DevicePlan::plain(instrument),
            effects: effects.iter().map(|effect| DevicePlan::plain(*effect)).collect(),
        }
    }

    fn refused(why: &str) -> Result<SetPlan, String> {
        Err(why.into())
    }

    fn set(parameter: &str, value: &str) -> Setting {
        Setting { parameter: parameter.into(), value: value.into() }
    }

    #[test]
    fn a_plan_is_described_with_a_line_for_each_track_it_adds_and_says_that_nothing_is_removed() {
        let plan = SetPlan::checked(
            Some(124.0),
            vec![
                track(" Drums ", "909 Core Kit", &["Saturator", " Compressor"]),
                track("Bass", "Drift", &[]),
            ],
        )
        .unwrap();

        assert_eq!(
            plan.describe(),
            "Adds to the set that is open in Live. Nothing in it is removed.\n\
             Tempo: 124 BPM, in place of the set's tempo\n\
             + Drums: 909 Core Kit, then Saturator, Compressor\n\
             + Bass: Drift"
        );
    }

    #[test]
    fn the_settings_of_a_device_are_described_after_its_name_and_trimmed() {
        let mut bass = track("Bass", "Drift", &["Reverb"]);
        bass.instrument.settings = vec![set(" Attack", "5 ms "), set("Release", "300 ms")];
        bass.effects[0].settings = vec![set("Dry/Wet", "25 %")];

        let plan = SetPlan::checked(None, vec![bass]).unwrap();

        assert_eq!(plan.tracks[0].instrument.settings[0], set("Attack", "5 ms"));
        assert!(
            plan.describe()
                .ends_with("+ Bass: Drift (Attack 5 ms, Release 300 ms), then Reverb (Dry/Wet 25 %)"),
            "{}",
            plan.describe()
        );
    }

    #[test]
    fn a_device_with_too_many_settings_or_an_empty_or_long_one_is_refused() {
        let with = |settings: Vec<Setting>| {
            let mut keys = track("Keys", "Drift", &[]);
            keys.instrument.settings = settings;
            SetPlan::checked(None, vec![keys])
        };
        assert_eq!(
            with((0..=MAX_SETTINGS).map(|_| set("Attack", "5 ms")).collect()),
            refused("A device has at most 8 settings.")
        );
        assert!(with(vec![set("", "5 ms")]).is_err());
        assert!(with(vec![set("Attack", " ")]).is_err());
        assert!(with(vec![set("Attack", &"9".repeat(MAX_VALUE_CHARS + 1))]).is_err());
        assert!(with(vec![set("Dry/Wet", "20 %")]).is_ok(), "a parameter may have a slash");
    }

    #[test]
    fn a_plan_without_a_tempo_leaves_the_tempo_of_the_set() {
        let plan = SetPlan::checked(None, vec![track("Keys", "Electric", &["Reverb"])]).unwrap();
        assert!(!plan.describe().contains("Tempo"));
    }

    #[test]
    fn a_plan_is_refused_for_a_tempo_live_does_not_take_no_tracks_too_many_of_them_or_a_bad_name() {
        let drums = || track("Drums", "909 Core Kit", &[]);
        assert_eq!(
            SetPlan::checked(Some(10.0), vec![drums()]),
            refused("The tempo must be from 20 to 999 BPM.")
        );
        assert!(SetPlan::checked(Some(f64::NAN), vec![drums()]).is_err());
        assert_eq!(SetPlan::checked(None, Vec::new()), refused("The plan has no tracks."));
        assert_eq!(
            SetPlan::checked(None, (0..=MAX_TRACKS).map(|_| drums()).collect()),
            refused("A plan has at most 8 tracks.")
        );
        assert_eq!(
            SetPlan::checked(None, vec![track("Bass", "Drift", &["a", "b", "c", "d", "e"])]),
            refused("A track has at most 4 effects.")
        );
        for bad in [track("", "Drift", &[]), track("Bass", " ", &[]), track("Bass", "../Drift", &[])] {
            assert!(SetPlan::checked(None, vec![bad]).is_err());
        }
        assert!(SetPlan::checked(None, vec![track("Bass", "Drift", &[&"x".repeat(41)])]).is_err());
    }
}
