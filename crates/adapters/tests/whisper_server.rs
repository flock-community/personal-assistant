//! ADR 0056: a voice note is transcribed by whisper.cpp's whisper-server, in one multipart request to `/inference`.

use std::sync::Arc;

use pa_adapters::outbound::transcription::WhisperServer;
use pa_application::port::outbound::{Transcriber, TranscriptionError};
use pa_application::testing::InMemoryStore;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn whisper(answer: ResponseTemplate) -> (MockServer, WhisperServer) {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/inference")).respond_with(answer).mount(&server).await;
    let transcriber =
        WhisperServer::new(&format!("{}/", server.uri()), "nl", Arc::new(InMemoryStore::default())).unwrap();
    (server, transcriber)
}

#[tokio::test]
async fn the_audio_goes_to_the_inference_path_as_a_wav_file_with_the_configured_language() {
    let (server, transcriber) = whisper(
        ResponseTemplate::new(200)
            .set_body_json(json!({ "text": " Eerst melk kopen.\n Dan Anouk bellen.\n" })),
    )
    .await;

    let text = transcriber.transcribe(b"RIFF-the-audio".to_vec()).await.unwrap();

    assert_eq!(text, "Eerst melk kopen. Dan Anouk bellen.");
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let content_type = requests[0].headers.get("content-type").unwrap().to_str().unwrap();
    assert!(content_type.starts_with("multipart/form-data"), "{content_type}");
    let body = String::from_utf8_lossy(&requests[0].body);
    assert!(body.contains("name=\"file\"; filename=\"voice-note.wav\""), "{body}");
    assert!(body.contains("RIFF-the-audio"));
    assert!(body.contains("name=\"language\"\r\n\r\nnl\r\n"), "{body}");
    assert!(body.contains("name=\"response_format\"\r\n\r\njson\r\n"), "{body}");
}

#[tokio::test]
async fn silence_is_an_empty_transcript() {
    let (_server, transcriber) =
        whisper(ResponseTemplate::new(200).set_body_json(json!({ "text": " [BLANK_AUDIO]\n" }))).await;

    assert_eq!(transcriber.transcribe(vec![0; 8]).await.unwrap(), "");
}

#[tokio::test]
async fn audio_the_server_refuses_fails_and_a_server_in_trouble_or_absent_is_unavailable() {
    let (_refusing, transcriber) =
        whisper(ResponseTemplate::new(400).set_body_string("Invalid request")).await;
    assert_eq!(
        transcriber.transcribe(vec![0; 8]).await.unwrap_err(),
        TranscriptionError::Failed("status 400".into())
    );

    let (_loading, transcriber) = whisper(ResponseTemplate::new(503)).await;
    assert_eq!(
        transcriber.transcribe(vec![0; 8]).await.unwrap_err(),
        TranscriptionError::Unavailable("status 503".into())
    );

    let absent =
        WhisperServer::new("http://127.0.0.1:9", "auto", Arc::new(InMemoryStore::default())).unwrap();
    assert_eq!(
        absent.transcribe(vec![0; 8]).await.unwrap_err(),
        TranscriptionError::Unavailable("no answer".into())
    );
}
