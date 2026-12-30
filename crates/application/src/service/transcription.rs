use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use tokio::sync::RwLock;

use crate::port::inbound::{InstallOutcome, Transcription, TranscriptionView};
use crate::port::outbound::{Clock, NotReady, SpeechServer, StoreError, Transcriber, TranscriptionError};
use crate::settings::LiveSettings;
use crate::transcription::speech_model;

/// The Transcription of voice notes on this machine (ADR 0068). It starts the Whisper server when a voice note
/// arrives, and [`TranscriptionService::stop_when_idle`] stops it again once it was idle for
/// `transcription.idle_minutes`, or once the user switched transcription off, so its memory goes back to the chat model.
pub struct TranscriptionService {
    transcriber: Arc<dyn Transcriber>,
    server: Arc<dyn SpeechServer>,
    settings: LiveSettings,
    clock: Arc<dyn Clock>,
    /// Held to read by each transcription from the start of the server to the transcript, and to write by a stop:
    /// the server is never stopped under a voice note.
    gate: RwLock<()>,
    /// When the last voice note was transcribed; None before the first, while no server of the backend runs.
    last_used: Mutex<Option<DateTime<Utc>>>,
}

impl TranscriptionService {
    pub fn new(
        transcriber: Arc<dyn Transcriber>,
        server: Arc<dyn SpeechServer>,
        settings: LiveSettings,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self { transcriber, server, settings, clock, gate: RwLock::new(()), last_used: Mutex::new(None) }
    }

    /// Stops the server the backend started when transcription is off, or when it had nothing to transcribe for
    /// `transcription.idle_minutes`. Speech being transcribed now keeps it running.
    pub async fn stop_when_idle(&self) {
        let Ok(_stopping) = self.gate.try_write() else { return };
        let settings = self.settings.get().transcription;
        let last_used = *self.last_used.lock().expect("transcription lock");
        let idle = last_used.is_none_or(|last_used| {
            self.clock.now() - last_used >= Duration::minutes(i64::from(settings.idle_minutes))
        });
        if !settings.enabled || idle {
            self.server.stop().await;
        }
    }

    async fn view_now(&self) -> TranscriptionView {
        TranscriptionView { settings: self.settings.get().transcription, status: self.server.status().await }
    }
}

#[async_trait]
impl Transcriber for TranscriptionService {
    async fn transcribe(&self, audio: Vec<u8>) -> Result<String, TranscriptionError> {
        let settings = self.settings.get().transcription;
        if !settings.enabled {
            return Err(TranscriptionError::Off(
                "Transcription is switched off under Features, Voice notes".into(),
            ));
        }
        let result = {
            let _transcribing = self.gate.read().await;
            let result = match self.server.ready(settings.speech_model()).await {
                Ok(()) => self.transcriber.transcribe(audio).await,
                Err(NotReady::NotInstalled(why)) => Err(TranscriptionError::Off(why)),
                Err(NotReady::Failed(cause)) => Err(TranscriptionError::Unavailable(cause)),
            };
            *self.last_used.lock().expect("transcription lock") = Some(self.clock.now());
            result
        };
        // With no idle time the memory goes back at once; a transcription that started meanwhile keeps the server.
        if settings.idle_minutes == 0 {
            self.stop_when_idle().await;
        }
        result
    }
}

#[async_trait]
impl Transcription for TranscriptionService {
    async fn view(&self) -> TranscriptionView {
        self.view_now().await
    }

    async fn install(&self) -> InstallOutcome {
        match self.server.install(self.settings.get().transcription.speech_model()) {
            Ok(()) => InstallOutcome::Started(Box::new(self.view_now().await)),
            Err(refusal) => InstallOutcome::Refused(refusal),
        }
    }

    async fn remove(&self, model: &str) -> Result<Option<TranscriptionView>, StoreError> {
        let Some(model) = speech_model(model) else { return Ok(None) };
        {
            let _stopping = self.gate.write().await;
            self.server.remove(model).await?;
        }
        Ok(Some(self.view_now().await))
    }

    async fn transcribe(&self, audio: Vec<u8>) -> Result<String, TranscriptionError> {
        Transcriber::transcribe(self, audio).await.map(|text| text.trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::port::outbound::SpeechServerState;
    use crate::settings::Settings;
    use crate::testing::{FakeSpeechServer, ScriptedTranscriber};
    use crate::transcription::TranscriptionSettings;

    struct ManualClock(Mutex<DateTime<Utc>>);

    impl ManualClock {
        fn advance(&self, minutes: i64) {
            *self.0.lock().unwrap() += Duration::minutes(minutes);
        }
    }

    impl Clock for ManualClock {
        fn now(&self) -> DateTime<Utc> {
            *self.0.lock().unwrap()
        }
    }

    struct Setup {
        service: TranscriptionService,
        server: Arc<FakeSpeechServer>,
        settings: LiveSettings,
        clock: Arc<ManualClock>,
    }

    fn setup(server: FakeSpeechServer) -> Setup {
        let server = Arc::new(server);
        let settings = LiveSettings::new(Settings::default());
        let clock = Arc::new(ManualClock(Mutex::new("2026-11-20T09:00:00Z".parse().unwrap())));
        let service = TranscriptionService::new(
            Arc::new(ScriptedTranscriber::hearing("Buy milk.")),
            server.clone(),
            settings.clone(),
            clock.clone(),
        );
        Setup { service, server, settings, clock }
    }

    fn switch(settings: &LiveSettings, transcription: TranscriptionSettings) {
        settings.set(Settings { transcription, ..settings.get() });
    }

    #[tokio::test]
    async fn a_voice_note_starts_the_server_with_the_chosen_model_and_it_stops_once_idle_for_the_set_minutes()
    {
        let s = setup(FakeSpeechServer::installed());
        switch(&s.settings, TranscriptionSettings { idle_minutes: 5, ..TranscriptionSettings::default() });

        assert_eq!(Transcriber::transcribe(&s.service, vec![0; 8]).await.unwrap(), "Buy milk.");
        assert_eq!(s.server.state(), SpeechServerState::Running { model: "large-v3-turbo".into() });

        s.clock.advance(4);
        s.service.stop_when_idle().await;
        assert!(matches!(s.server.state(), SpeechServerState::Running { .. }), "4 of 5 minutes idle");

        s.clock.advance(1);
        s.service.stop_when_idle().await;
        assert_eq!(s.server.state(), SpeechServerState::Stopped);
    }

    #[tokio::test]
    async fn with_no_idle_time_the_server_stops_as_soon_as_the_transcript_is_back() {
        let s = setup(FakeSpeechServer::installed());
        switch(&s.settings, TranscriptionSettings { idle_minutes: 0, ..TranscriptionSettings::default() });

        assert_eq!(Transcriber::transcribe(&s.service, vec![0; 8]).await.unwrap(), "Buy milk.");

        assert_eq!(s.server.state(), SpeechServerState::Stopped);
        assert_eq!(s.server.starts(), 1);
    }

    #[tokio::test]
    async fn switched_off_it_transcribes_nothing_and_stops_the_server_at_once() {
        let s = setup(FakeSpeechServer::installed());
        Transcriber::transcribe(&s.service, vec![0; 8]).await.unwrap();

        switch(&s.settings, TranscriptionSettings { enabled: false, ..TranscriptionSettings::default() });

        assert!(matches!(
            Transcriber::transcribe(&s.service, vec![0; 8]).await,
            Err(TranscriptionError::Off(_))
        ));
        s.service.stop_when_idle().await;
        assert_eq!(s.server.state(), SpeechServerState::Stopped);
    }

    #[tokio::test]
    async fn a_model_that_is_not_installed_is_off_with_the_reason_and_a_server_that_fails_is_unavailable() {
        let s = setup(FakeSpeechServer::empty());
        assert_eq!(
            Transcriber::transcribe(&s.service, vec![0; 8]).await,
            Err(TranscriptionError::Off("The model large-v3-turbo is not installed".into()))
        );

        let s = setup(FakeSpeechServer::failing("whisper-server exited"));
        assert_eq!(
            Transcriber::transcribe(&s.service, vec![0; 8]).await,
            Err(TranscriptionError::Unavailable("whisper-server exited".into()))
        );
    }

    #[tokio::test]
    async fn the_install_is_for_the_chosen_model_and_a_model_outside_the_list_is_not_removed() {
        let s = setup(FakeSpeechServer::empty());
        switch(
            &s.settings,
            TranscriptionSettings { model: "small".into(), ..TranscriptionSettings::default() },
        );

        assert!(matches!(s.service.install().await, InstallOutcome::Started(_)));
        assert_eq!(s.server.installs(), ["small"]);

        assert_eq!(s.service.remove("tiny").await.unwrap(), None);
        assert!(s.service.remove("small").await.unwrap().is_some());
        assert_eq!(s.server.removed(), ["small"]);
    }
}
