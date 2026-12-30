mod support;

use std::collections::HashMap;

use pa_application::port::inbound::{
    Attachments, Erase, EverythingErasure, SendMessages, SendOutcome, Sessions, Upload, UploadOutcome,
};
use pa_application::settings::Settings;
use pa_domain::attachment::{Attachment, AttachmentKind};
use pa_domain::model::{AttachmentId, Message, SessionId, UserMessage};
use support::{App, settings};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-pixels-";
const MP4: &[u8] = b"\0\0\0\x18ftypisom-frames-";

fn upload(name: &str, media_type: &str, bytes: &[u8]) -> Upload {
    Upload {
        id: AttachmentId::mint(),
        name: name.into(),
        media_type: media_type.into(),
        bytes: bytes.to_vec(),
    }
}

fn with(change: impl FnOnce(&mut Settings)) -> App {
    let mut settings = settings();
    change(&mut settings);
    App::with_settings(settings)
}

impl App {
    async fn stored(&self, upload: Upload) -> Attachment {
        match self.attachments.upload(upload).await.unwrap() {
            UploadOutcome::Stored(attachment) => attachment,
            other => panic!("not stored: {other:?}"),
        }
    }

    async fn send_with(&self, text: &str, attachments: &[&Attachment]) -> (SessionId, UserMessage) {
        let message = self.message(text);
        let outcome = self.send_attached(&message, attachments.iter().map(|a| a.id).collect()).await;
        let SendOutcome::Accepted { session_id, .. } = outcome else { panic!("not accepted: {outcome:?}") };
        self.replies.idle(&session_id).await;
        (session_id, message)
    }

    async fn send_attached(&self, message: &UserMessage, ids: Vec<AttachmentId>) -> SendOutcome {
        self.sessions
            .send(SendMessages {
                session_id: None,
                client_group_ref: None,
                messages: vec![message.clone()],
                attached: HashMap::from([(message.id, ids)]),
            })
            .await
            .unwrap()
    }

    fn last_user_message(&self) -> UserMessage {
        self.fakes
            .model
            .last_context()
            .messages
            .iter()
            .rev()
            .find_map(Message::as_user)
            .cloned()
            .expect("a user Message")
    }
}

#[tokio::test]
async fn an_image_is_recognised_from_its_bytes() {
    let app = App::new();

    let image = app.stored(upload("dir/cat.png", "", PNG)).await;

    assert_eq!(image.kind, AttachmentKind::Image);
    assert_eq!(image.media_type, "image/png");
    assert_eq!(image.name, "cat.png");
    assert_eq!(image.size, PNG.len() as u64);
}

#[tokio::test]
async fn a_file_declared_an_image_that_is_not_one_is_refused() {
    let app = App::new();

    let outcome = app.attachments.upload(upload("cat.png", "image/png", b"not an image")).await.unwrap();

    assert_eq!(outcome, UploadOutcome::NotTheDeclaredType);
    assert!(app.fakes.store.attachment_ids().is_empty());
}

#[tokio::test]
async fn an_upload_over_its_kind_limit_is_refused_and_a_video_has_its_own() {
    let app = with(|s| {
        s.attachments.max_file_mb = 1;
        s.attachments.max_video_mb = 3;
    });
    let big = vec![b'a'; 2 * 1024 * 1024];
    let mut video = MP4.to_vec();
    video.resize(2 * 1024 * 1024, 0);

    let text = app.attachments.upload(upload("big.txt", "text/plain", &big)).await.unwrap();
    let clip = app.attachments.upload(upload("clip.mp4", "video/mp4", &video)).await.unwrap();

    assert_eq!(text, UploadOutcome::TooLarge { limit: 1024 * 1024 });
    assert!(matches!(clip, UploadOutcome::Stored(Attachment { kind: AttachmentKind::Video, .. })));
}

#[tokio::test]
async fn an_empty_upload_is_refused() {
    let app = App::new();

    assert_eq!(
        app.attachments.upload(upload("x.txt", "text/plain", b"")).await.unwrap(),
        UploadOutcome::Empty
    );
}

#[tokio::test]
async fn an_upload_sent_again_is_stored_once() {
    let app = App::new();
    let first = upload("notes.md", "text/markdown", b"# Notes");
    let again = Upload { bytes: b"# Other".to_vec(), ..first.clone() };

    let stored = app.stored(first).await;
    let repeated = app.stored(again).await;

    assert_eq!(stored, repeated);
    assert_eq!(app.fakes.store.attachment_ids().len(), 1);
}

#[tokio::test]
async fn the_model_is_sent_an_image_after_the_text_that_names_it() {
    let app = App::new();
    let image = app.stored(upload("cat.png", "image/png", PNG)).await;

    app.send_with("What breed is this?", &[&image]).await;

    let sent = app.last_user_message();
    assert!(sent.text.ends_with(
        "What breed is this?\n\n[Image attached: cat.png (image/png, 16 B). It follows this message.]"
    ));
    assert_eq!(sent.attachments, vec![image.clone()]);
    assert_eq!(
        app.fakes.model.last_context().media.get(&image.id).map(|files| files[0].as_slice()),
        Some(PNG)
    );
}

#[tokio::test]
async fn without_vision_the_model_is_told_it_cannot_see_the_image() {
    let app = with(|s| s.attachments.vision = false);
    let image = app.stored(upload("cat.png", "image/png", PNG)).await;

    app.send_with("Look", &[&image]).await;

    let sent = app.last_user_message();
    assert!(sent.text.contains("You cannot see images with the model in use"));
    assert!(sent.attachments.is_empty());
    assert!(app.fakes.model.last_context().media.is_empty());
}

#[tokio::test]
async fn the_pages_of_a_pdf_with_pictures_follow_the_text_up_to_four() {
    let app = App::new();
    let report = app.stored(upload("report.pdf", "application/pdf", b"%PDF-Sales rose <image>")).await;
    let deck = app
        .stored(upload("deck.pdf", "application/pdf", format!("%PDF-{}", "<image>".repeat(9)).as_bytes()))
        .await;

    app.send_with("What does the chart show?", &[&report, &deck]).await;

    let text = app.last_user_message().text;
    assert!(text.contains("Sales rose <image>\n</attachment>"));
    assert!(text.ends_with(
        "[The first page of report.pdf with a picture follows this message as an image.]\n\n\
         [The first 4 pages of deck.pdf with pictures follow this message as images.]"
    ));
    let media = app.fakes.model.last_context().media;
    assert_eq!(*media[&report.id], [b"page 1".to_vec()]);
    assert_eq!(media[&deck.id].len(), 4);
    assert!(app.fakes.model.last_extraction_prompt().conversation.media.is_empty());
}

#[tokio::test]
async fn a_later_reply_and_one_after_a_restart_still_send_the_pages_of_a_pdf() {
    let app = App::new();
    let report = app.stored(upload("report.pdf", "application/pdf", b"%PDF-Sales rose <image>")).await;
    let (session, _) = app.send_with("Look", &[&report]).await;

    app.send(Some(&session), "And the axis?").await;
    assert_eq!(*app.fakes.model.last_context().media[&report.id], [b"page 1".to_vec()]);

    let again = app.restarted();
    again.send(Some(&session), "And the legend?").await;
    assert_eq!(*again.fakes.model.last_context().media[&report.id], [b"page 1".to_vec()]);
}

#[tokio::test]
async fn without_vision_the_model_is_told_that_a_pdf_holds_pictures_it_cannot_see() {
    let app = with(|s| s.attachments.vision = false);
    let report = app.stored(upload("report.pdf", "application/pdf", b"%PDF-Sales rose <image>")).await;

    app.send_with("Look", &[&report]).await;

    assert!(app.last_user_message().text.contains("[report.pdf holds pictures. You cannot see images"));
    assert!(app.fakes.model.last_context().media.is_empty());
}

#[tokio::test]
async fn a_video_is_sent_only_when_the_model_takes_videos() {
    let off = App::new();
    let clip = off.stored(upload("clip.mp4", "video/mp4", MP4)).await;
    off.send_with("Watch", &[&clip]).await;
    assert!(off.last_user_message().text.contains("You cannot watch videos with the model in use"));
    assert!(off.fakes.model.last_context().media.is_empty());

    let on = with(|s| s.attachments.video = true);
    let clip = on.stored(upload("clip.mp4", "video/mp4", MP4)).await;
    on.send_with("Watch", &[&clip]).await;
    assert!(on.last_user_message().text.contains("[Video attached: clip.mp4 (video/mp4, 20 B). It follows"));
    assert!(on.fakes.model.last_context().media.contains_key(&clip.id));
}

#[tokio::test]
async fn a_document_is_read_into_the_message_and_cut_at_its_cap() {
    let app = with(|s| s.attachments.document_tokens = 20);
    let short = app.stored(upload("plan.md", "text/markdown", b"Step one. Step two.")).await;
    let long = app
        .stored(upload("book.pdf", "application/pdf", format!("%PDF-{}", "word ".repeat(200)).as_bytes()))
        .await;

    app.send_with("Read these", &[&short, &long]).await;

    let text = app.last_user_message().text;
    assert!(text.contains(
        "<attachment name=\"plan.md\" type=\"text/markdown\">\nStep one. Step two.\n</attachment>"
    ));
    assert!(text.contains("<attachment name=\"book.pdf\" type=\"application/pdf\">\nword"));
    assert!(text.contains("[The document is longer: only its first 20 tokens are shown.]"));
    assert_eq!(long.kind, AttachmentKind::Document);
}

#[tokio::test]
async fn any_other_file_is_named_with_its_type_and_size() {
    let app = App::new();
    let file = app.stored(upload("data.bin", "application/x-thing", b"\0\x01\x02")).await;

    app.send_with("Here", &[&file]).await;

    assert_eq!(file.kind, AttachmentKind::File);
    assert!(app.last_user_message().text.contains(
        "[File attached: data.bin (application/x-thing, 3 B). Its content cannot be read as text.]"
    ));
}

#[tokio::test]
async fn extraction_reads_that_a_file_was_sent_and_not_what_it_holds() {
    let app = App::new();
    let document = app.stored(upload("diary.txt", "text/plain", b"Secret line from the file")).await;

    app.send_with("Thoughts?", &[&document]).await;

    let instruction = app.fakes.model.last_extraction_prompt().instruction;
    assert!(instruction.contains("[Document attached: diary.txt (text/plain, 25 B)]"));
    assert!(!instruction.contains("Secret line"));
    assert!(app.fakes.model.last_extraction_prompt().conversation.media.is_empty());
}

#[tokio::test]
async fn the_session_shows_each_message_with_its_attachments() {
    let app = App::new();
    let image = app.stored(upload("cat.png", "image/png", PNG)).await;

    let (session, message) = app.send_with("Look", &[&image]).await;

    let view = app.session(&session).await;
    let stored = view.session.user_messages().find(|m| m.id == message.id).unwrap();
    assert_eq!(stored.attachments, vec![image]);
}

#[tokio::test]
async fn a_message_naming_an_unknown_upload_is_refused_and_nothing_is_stored() {
    let app = App::new();
    let message = app.message("Look");

    let outcome = app.send_attached(&message, vec![AttachmentId::mint()]).await;

    assert!(matches!(outcome, SendOutcome::InvalidAttachments(_)));
    assert!(app.sessions.list().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_upload_goes_with_one_message_only() {
    let app = App::new();
    let image = app.stored(upload("cat.png", "image/png", PNG)).await;
    app.send_with("First", &[&image]).await;

    let outcome = app.send_attached(&app.message("Second"), vec![image.id]).await;

    assert!(matches!(outcome, SendOutcome::InvalidAttachments(reason) if reason.contains("another Message")));
}

#[tokio::test]
async fn a_message_takes_at_most_the_configured_number_of_attachments() {
    let app = with(|s| s.attachments.max_per_message = 1);
    let one = app.stored(upload("a.txt", "text/plain", b"a")).await;
    let two = app.stored(upload("b.txt", "text/plain", b"b")).await;

    let outcome = app.send_attached(&app.message("Both"), vec![one.id, two.id]).await;

    assert!(matches!(outcome, SendOutcome::InvalidAttachments(reason) if reason.contains("more than 1")));
}

#[tokio::test]
async fn erase_everything_destroys_every_attachment_sent_or_not() {
    let app = App::new();
    let sent = app.stored(upload("cat.png", "image/png", PNG)).await;
    app.stored(upload("unsent.txt", "text/plain", b"draft")).await;
    app.send_with("Look", &[&sent]).await;

    let EverythingErasure::Erased { data, .. } = app.erase.erase_everything("ERASE", false).await.unwrap()
    else {
        panic!("confirmed")
    };

    assert_eq!(data.attachments, 2);
    assert!(app.fakes.store.attachment_ids().is_empty());
    assert!(app.attachments.download(sent.id).unwrap().is_none());
}

#[tokio::test]
async fn an_attachment_downloads_with_its_bytes() {
    let app = App::new();
    let image = app.stored(upload("cat.png", "image/png", PNG)).await;

    let (attachment, bytes) = app.attachments.download(image.id).unwrap().unwrap();

    assert_eq!(attachment, image);
    assert_eq!(bytes, PNG);
}

#[tokio::test]
async fn extraction_reads_no_document_text_in_the_conversation_it_is_given() {
    let app = App::new();
    let document = app.stored(upload("diary.txt", "text/plain", b"Secret line from the file")).await;

    app.send_with("Thoughts?", &[&document]).await;

    let conversation = app.fakes.model.last_extraction_prompt().conversation;
    let texts: Vec<&str> = conversation.messages.iter().map(Message::text).collect();
    assert!(!texts.iter().any(|text| text.contains("Secret line")), "{texts:?}");
}

#[tokio::test]
async fn an_upload_named_by_two_messages_of_one_batch_is_refused() {
    let app = App::new();
    let image = app.stored(upload("cat.png", "image/png", PNG)).await;
    let (first, second) = (app.message("First"), app.message("Second"));

    let outcome = app
        .sessions
        .send(SendMessages {
            session_id: None,
            client_group_ref: None,
            messages: vec![first.clone(), second.clone()],
            attached: HashMap::from([(first.id, vec![image.id]), (second.id, vec![image.id])]),
        })
        .await
        .unwrap();

    assert!(matches!(outcome, SendOutcome::InvalidAttachments(_)), "{outcome:?}");
}

#[tokio::test]
async fn a_message_refused_for_its_attachments_opens_no_session() {
    let app = App::new();
    let message = app.message("Look");

    let outcome = app.send_attached(&message, vec![AttachmentId::mint()]).await;

    assert!(matches!(outcome, SendOutcome::InvalidAttachments(_)));
    let held = pa_application::port::outbound::SessionRepository::all(app.fakes.store.as_ref()).unwrap();
    assert!(held.is_empty(), "{held:?}");
}
