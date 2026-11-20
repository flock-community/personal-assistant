//! The Whisper models the user can install and choose for the Transcription of voice notes (ADR 0052), and the
//! Harness Settings that say whether and with which model the backend transcribes.

/// A Whisper model in the ggml format of whisper.cpp. `bytes` and `sha256` are those Hugging Face publishes for the
/// file: the install keeps a download only when both match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeechModel {
    /// The name in `transcription.model`, and in the file name `ggml-<name>.bin`.
    pub name: &'static str,
    pub label: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    /// What the user reads next to it: what it is good at, and what it costs.
    pub note: &'static str,
}

impl SpeechModel {
    pub fn file_name(&self) -> String {
        format!("ggml-{}.bin", self.name)
    }

    /// The fixed address the install downloads it from.
    pub fn url(&self) -> String {
        format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{}", self.file_name())
    }
}

/// From the smallest to the largest.
pub const SPEECH_MODELS: [SpeechModel; 4] = [
    SpeechModel {
        name: "small",
        label: "Small",
        bytes: 487_601_967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
        note: "Fast and light. Mishears more names and mixed Dutch and English.",
    },
    SpeechModel {
        name: "large-v3-turbo-q5_0",
        label: "Large v3 turbo, compressed",
        bytes: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        note: "Close to the full model at a third of its memory.",
    },
    SpeechModel {
        name: "large-v3-turbo-q8_0",
        label: "Large v3 turbo, lightly compressed",
        bytes: 874_188_075,
        sha256: "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1",
        note: "Nearly the full model at half its memory.",
    },
    SpeechModel {
        name: "large-v3-turbo",
        label: "Large v3 turbo",
        bytes: 1_624_555_275,
        sha256: "1fc70f774d38eb169993ac391eea357ef47c88757ef72ee5943879b7e8e2bc69",
        note: "The best transcripts of Dutch, English and the two mixed.",
    },
];

pub const DEFAULT_SPEECH_MODEL: &str = "large-v3-turbo";

pub fn speech_model(name: &str) -> Option<&'static SpeechModel> {
    SPEECH_MODELS.iter().find(|model| model.name == name)
}

/// Whether the backend transcribes the audio of a voice note, with which model, and how long the Whisper server it
/// started may stay idle before it is stopped and its memory is free again. 0 stops it as soon as a transcription is
/// done: loading the model again takes about a second on an M-series Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranscriptionSettings {
    pub enabled: bool,
    /// One of [`SPEECH_MODELS`].
    pub model: String,
    pub idle_minutes: u32,
}

impl Default for TranscriptionSettings {
    fn default() -> Self {
        Self { enabled: true, model: DEFAULT_SPEECH_MODEL.into(), idle_minutes: 0 }
    }
}

impl TranscriptionSettings {
    pub fn speech_model(&self) -> &'static SpeechModel {
        speech_model(&self.model).unwrap_or(&SPEECH_MODELS[SPEECH_MODELS.len() - 1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_model_is_in_the_list_and_every_model_has_a_hash_of_64_hex_digits() {
        assert!(speech_model(DEFAULT_SPEECH_MODEL).is_some());
        for model in SPEECH_MODELS {
            assert_eq!(model.sha256.len(), 64, "{}", model.name);
            assert!(model.sha256.chars().all(|c| c.is_ascii_hexdigit()), "{}", model.name);
        }
    }

    #[test]
    fn a_model_is_downloaded_from_the_whisper_cpp_repository_by_its_file_name() {
        assert_eq!(
            speech_model("small").unwrap().url(),
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin"
        );
    }
}
