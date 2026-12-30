# A Message carries Attachments, and the model reads of each what it can take

## Context

- The user wants to send images, videos and other files with a Message, by a picker, a drop or a paste.
- Most chat models the user runs locally are multimodal: llama-server and oMLX serve them with their vision projector
  and take images. Few local servers take a video: vLLM and the Qwen-VL servers read a `video_url` part.
- The model servers speak the OpenAI chat completions shape (ADR 0005). A user message there holds text, or a list of
  content parts. An image part is `image_url` with a URL; a data URL carries the bytes.
- The model server does not tell the backend whether the model takes images or videos.
- The user's database is a SQLCipher file (ADR 0030). Everything in it is encrypted. Erase Everything empties every table
  of Personal Data (ADR 0041).
- The client writes a Message to the Capture Buffer before the backend acknowledges it (ADR 0010). The backend takes a
  JSON request body of at most 2 MiB.
- Only the Connector process may start a process (ADR 0020, the egress test). Frames from a video need `ffmpeg`, which is
  a process.
- Every stored Message from the user is asserted by the user (ADR 0011). Extraction writes Facts from what the user said
  (ADR 0015).

## Decision

A Message from the user carries Attachments, in order. The client uploads each file to `PUT /attachments/{id}` before
the Message, under an id it mints, and the Message names the ids. The backend recognises the kind from the bytes: an
Image (PNG, JPEG, GIF, WebP), a Video (MP4, WebM, QuickTime), a Document (PDF, Word, or UTF-8 text such as Markdown or
code), or a File (anything else, an image or a video of another type such as HEIC, BMP or AVI among them). An MP4
container is a Video only under a video brand, so M4A audio and HEIF photos are Files. A file declared one of the
image or video types above that the bytes do not bear out is refused. The backend stores the bytes, the kind and the
text it reads from a Document in the `attachments` table of the database. A batch that names an upload it cannot send,
or names one upload twice, is refused whole and opens no Session.

Context Assembly puts after the text of the Message one block for each Attachment. A Document gives its text between
`<attachment>` markers, cut to `attachments.document_tokens` with a note. An Image or a Video gives a line that names
it. The model gateway sends each Image as an `image_url` part and each Video as a `video_url` part, as data URLs, after
the text. It sends them only while `attachments.vision` (on by default) or `attachments.video` (off by default) is on;
otherwise the line tells the model that it cannot see the file. A PDF also gives its pages that hold a picture:
when a turn first needs them, the backend draws the first four from the stored PDF as PNG images of 1,280 pixels on the
longer side. It keeps the pages of the last eight PDFs in memory and stores none. While `attachments.vision` is on, the gateway sends them as `image_url` parts, as many as
fit part 7 beside the text of the Message, and a line says which follow. A File gives a line with its name, type and size.
Context Assembly counts each Image, Video or page of a PDF it sends as 1,024 tokens.

Extraction reads one line per Attachment that names it, and never its content or its bytes.

## Why

- The upload before the Message keeps the Message a small JSON body and its acknowledgement a durable write. An id the
  client mints makes a second upload after a lost answer harmless, as the Message id does for a Message.
- Bytes in the database are encrypted with the rest, and Erase Everything destroys them with one more statement.
  Files in a folder would need their own encryption and their own erase.
- Data URLs in content parts are the one image form that llama-server, oMLX and vLLM all read. The backend needs no
  second endpoint per engine.
- The user knows which model they serve. A switch that the user sets is right for each model; a guess from the model
  name is not.
- A model that cannot take an image still answers, and tells the user that it cannot see the file. A send never fails
  because of the model.
- What a file holds is not something the user said. Facts from a document would be Facts the user never asserted.

## Considered options

- **The bytes in the Message, as base64 in the JSON body.** Rejected. A video passes the body limit, and a lost answer
  sends all of it again.
- **The drawn pages in a table.** Rejected. They are a second copy of Personal Data that the stored PDF can give again,
  and a merged migration stays (ADR 0016).
- **Files in a folder next to the database.** Rejected. They need encryption of their own, and Erase Everything must
  reach a second place.
- **Frames of a video, taken with `ffmpeg`, sent as images.** Rejected. It starts a process outside the Connector
  process, against the egress rule. A model without video support reads the line that names the video.
- **Every page of a PDF as an image.** Rejected. The text of most pages reads well, and a page takes the room of 1,024
  tokens.
- **The images embedded in a PDF, taken out one by one.** Rejected. PDF has many image encodings, colour spaces and
  masks, and an image without its page loses its caption. The crate `hayro` draws a page in memory, in safe Rust, and
  starts no process.
- **Extraction reads the document text.** Rejected. It writes Facts the user did not assert.

## Consequences

- Each turn sends the images and videos of every Message in its window again. An image takes the room of 1,024 tokens of
  part 5, so older turns leave the window sooner.
- A request with a video can be large: the video is sent whole, base64-encoded. `attachments.max_video_mb` (200 MiB by
  default) limits it; the HTTP limit of an upload is 512 MiB.
- The pages of a scanned PDF are pictures, so the model reads the first four of them. It is not told what the later
  pages hold.
- A chart drawn with lines and text is no picture, so a page with only such a chart is not sent as an image. The first
  200 pages are searched.
- After a restart, the first reply in a Session with a PDF in it draws the pages again. Erase Everything drops the pages
  in memory too. Of a Session with more than eight PDFs, the last eight send pages.
- An upload that no Message names is erased after seven days.
- `GET /attachments/{id}` serves an Image or a Video inline and any other file as a download, so a file never runs as a
  page of the client's origin. It answers `Cache-Control: no-store`, so no browser keeps a file past Erase Everything, and serves a
  `Range`, so WebKit plays a video.
- A Message whose file the backend refuses stays in the client's buffer; the later Messages of its Session are still
  sent.
- The text of a Document counts as part of the Message for Recall's window and for the chunking of a long input (ADR
  0015).
- Open this decision again when a model server says which inputs a model takes, or when a local server takes PDF or
  audio parts.

This ADR was numbered 0044 until 2026-11-20. The comment in `V21__attachments.sql` still says 0044, because merged
migrations are not edited (ADR 0016).
