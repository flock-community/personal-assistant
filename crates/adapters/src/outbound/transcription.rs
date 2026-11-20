//! Speech to text for voice notes (ADR 0034): whisper.cpp's `whisper-server` on this machine. The audio goes to the
//! configured server in one request and is kept nowhere. Its client reaches only the origin of that server
//! (ADR 0031). No log line and no error carries audio or a transcript.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use pa_application::port::outbound::{BlockedCallLog, Transcriber, TranscriptionError};
use reqwest::multipart::{Form, Part};
use serde::Deserialize;

use super::egress::{Egress, GuardedClient};

mod server;

pub use server::{WHISPER_CPP_TAG, WhisperProcess, WhisperProcessConfig};

pub struct WhisperServer {
    client: GuardedClient,
    inference: String,
    language: String,
}

#[derive(Deserialize)]
struct Transcript {
    text: String,
}

impl WhisperServer {
    /// `language` is a Whisper language code such as `nl` or `en`, or `auto` to let the model detect it.
    pub fn new(base_url: &str, language: &str, blocked: Arc<dyn BlockedCallLog>) -> Result<Self, String> {
        // A long voice note takes minutes on a small machine; a server that is not there refuses at once.
        let client = Egress::allowing([base_url], blocked)
            .client(|builder| {
                builder.connect_timeout(Duration::from_secs(2)).timeout(Duration::from_secs(900))
            })
            .map_err(|_| "could not build the HTTP client".to_string())?;
        Ok(Self {
            client,
            inference: format!("{}/inference", base_url.trim().trim_end_matches('/')),
            language: language.to_string(),
        })
    }
}

#[async_trait]
impl Transcriber for WhisperServer {
    async fn transcribe(&self, audio: Vec<u8>) -> Result<String, TranscriptionError> {
        let unavailable = |cause: &str| TranscriptionError::Unavailable(cause.to_string());
        let file = Part::bytes(audio)
            .file_name("voice-note.wav")
            .mime_str("audio/wav")
            .map_err(|_| TranscriptionError::Failed("could not build the request".into()))?;
        let form = Form::new()
            .part("file", file)
            .text("response_format", "json")
            .text("temperature", "0.0")
            .text("language", self.language.clone());
        let response = self
            .client
            .post(&self.inference)
            .map_err(|_| unavailable("the transcription server is not on the egress allowlist"))?
            .multipart(form)
            .send()
            .await
            .map_err(|e| unavailable(if e.is_timeout() { "timed out" } else { "no answer" }))?;
        let status = response.status();
        if status.is_server_error() {
            return Err(TranscriptionError::Unavailable(format!("status {}", status.as_u16())));
        }
        if !status.is_success() {
            return Err(TranscriptionError::Failed(format!("status {}", status.as_u16())));
        }
        let transcript: Transcript = response
            .json()
            .await
            .map_err(|_| TranscriptionError::Failed("the answer holds no transcript".into()))?;
        Ok(spoken(&transcript.text))
    }
}

/// The transcript on one line, without Whisper's annotations for what is not speech, such as `[BLANK_AUDIO]` or
/// `(wind blowing)` on a line of its own. A voice note of silence is the empty string.
fn spoken(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.lines()
        .map(str::trim)
        .filter(|line| !(line.starts_with('(') && line.ends_with(')')))
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::spoken;

    #[test]
    fn the_segments_of_a_transcript_are_joined_on_one_line() {
        assert_eq!(
            spoken(" Eerst de boodschappen.\n Then call Anouk (my sister).\n"),
            "Eerst de boodschappen. Then call Anouk (my sister)."
        );
    }

    #[test]
    fn annotations_for_what_is_not_speech_are_left_out_so_silence_is_empty() {
        assert_eq!(spoken(" [BLANK_AUDIO]\n"), "");
        assert_eq!(spoken(" (wind blowing)\n [MUSIC]\n"), "");
        assert_eq!(spoken(" [BLANK_AUDIO] Buy milk.\n (sighs)\n"), "Buy milk.");
    }
}
