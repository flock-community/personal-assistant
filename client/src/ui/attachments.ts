/**
 * Attachments in the composer and the transcript (ADR 0059): files the user adds before sending, and how a stored one
 * is shown. The backend decides a file's kind from its bytes; the client's guess only picks a preview.
 */

import { attachmentUrl, type AttachmentInfo, type AttachmentKind, type PendingAttachment } from "../capture/port";

/** The default of attachments.max_per_message; the backend refuses more with invalid-attachments. */
export const MAX_ATTACHMENTS = 10;

const DOCUMENT_TYPES = [
  "application/pdf",
  "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
  "application/json",
];

const DOCUMENT_EXTENSIONS = /\.(md|markdown|txt|csv|json|ya?ml|toml|xml|html?|rs|py|js|ts|tsx|jsx|kt|java|go|c|h|cpp|sh|sql|docx|pdf)$/i;

export function guessKind(mediaType: string, name = ""): AttachmentKind {
  if (/^image\/(png|jpeg|gif|webp)$/.test(mediaType)) return "IMAGE";
  if (/^video\/(mp4|webm|quicktime)$/.test(mediaType)) return "VIDEO";
  if (mediaType.startsWith("text/") || DOCUMENT_TYPES.includes(mediaType) || DOCUMENT_EXTENSIONS.test(name)) {
    return "DOCUMENT";
  }
  return "FILE";
}

export function pendingAttachment(file: File, mint: () => string = () => crypto.randomUUID()): PendingAttachment {
  return { attachmentId: mint(), name: file.name || "attachment", mediaType: file.type, size: file.size, blob: file };
}

/** How a file not stored yet shows: from the bytes on this device. */
export function localInfo(attachment: PendingAttachment, url?: string): AttachmentInfo {
  return {
    attachmentId: attachment.attachmentId,
    name: attachment.name,
    mediaType: attachment.mediaType,
    size: attachment.size,
    kind: guessKind(attachment.mediaType, attachment.name),
    localUrl: url ?? objectUrl(attachment.blob),
  };
}

function objectUrl(blob: Blob): string | undefined {
  try {
    return URL.createObjectURL(blob);
  } catch {
    return undefined;
  }
}

/** Where to read a file's bytes: on this device until it is stored. */
export function sourceOf(attachment: AttachmentInfo): string {
  return attachment.localUrl ?? attachmentUrl(attachment.attachmentId);
}

export function readableSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let size = bytes / 1024;
  let unit = 0;
  while (size >= 1024 && unit < units.length - 1) {
    size /= 1024;
    unit += 1;
  }
  return `${size.toFixed(1)} ${units[unit]}`;
}

/** The files of a drop or a paste. A paste of text only carries none. */
export function filesOf(transfer: DataTransfer | null): File[] {
  if (!transfer) return [];
  return Array.from(transfer.files ?? []);
}

/** Why the backend refused an upload, in words for the user. */
export function refusalText(code: string, description?: string): string {
  switch (code) {
    case "attachment-too-large":
      return description ?? "Too large";
    case "unsupported-media-type":
      return "Not an image or video the assistant can send";
    default:
      return description ?? "Refused";
  }
}
