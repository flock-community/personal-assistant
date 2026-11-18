import type { AttachmentInfo } from "../capture/port";
import { readableSize, sourceOf } from "./attachments";

/** The files a Message was sent with, in the transcript: images and videos inline, any other file as a download. */
export function AttachmentList({ attachments }: { attachments: AttachmentInfo[] }) {
  if (attachments.length === 0) return null;
  return (
    <ul aria-label="Attachments" className="attachment-list m-0 flex max-w-[85%] list-none flex-wrap justify-end gap-2 p-0">
      {attachments.map((attachment) => (
        <li key={attachment.attachmentId} className="attachment-item" data-kind={attachment.kind}>
          <AttachmentView attachment={attachment} />
        </li>
      ))}
    </ul>
  );
}

function AttachmentView({ attachment }: { attachment: AttachmentInfo }) {
  const src = sourceOf(attachment);
  if (attachment.kind === "IMAGE") {
    return (
      <a href={src} target="_blank" rel="noreferrer" className="attachment-media">
        <img src={src} alt={attachment.name} loading="lazy" className="attachment-image" />
      </a>
    );
  }
  if (attachment.kind === "VIDEO") {
    return (
      <video src={src} controls preload="metadata" className="attachment-video" aria-label={attachment.name}>
        <a href={src} download={attachment.name}>
          {attachment.name}
        </a>
      </video>
    );
  }
  return (
    <a href={src} download={attachment.name} className="attachment-file hud-chip">
      <span aria-hidden="true" className="attachment-file-icon">
        {attachment.kind === "DOCUMENT" ? "▤" : "▢"}
      </span>
      <span className="attachment-file-name">{attachment.name}</span>
      <span className="attachment-file-size">{readableSize(attachment.size)}</span>
    </a>
  );
}
