import { describe, expect, it } from "vitest";
import { guessKind, localInfo, pendingAttachment, readableSize, refusalText, sourceOf } from "./attachments";

describe("attachments", () => {
  it("guesses a preview from the type and the name; the backend decides from the bytes", () => {
    expect(guessKind("image/png")).toBe("IMAGE");
    expect(guessKind("image/heic")).toBe("FILE");
    expect(guessKind("video/quicktime")).toBe("VIDEO");
    expect(guessKind("application/pdf")).toBe("DOCUMENT");
    expect(guessKind("", "notes.md")).toBe("DOCUMENT");
    expect(guessKind("application/zip", "a.zip")).toBe("FILE");
  });

  it("reads sizes as a person does", () => {
    expect(readableSize(812)).toBe("812 B");
    expect(readableSize(3_500)).toBe("3.4 KB");
    expect(readableSize(1_300_000)).toBe("1.2 MB");
  });

  it("mints an id per file and shows a file not stored yet from the device", () => {
    const file = new File(["hello"], "hi.txt", { type: "text/plain" });

    const pending = pendingAttachment(file, () => "a-1");
    const info = localInfo(pending, "blob:local");

    expect(pending).toMatchObject({ attachmentId: "a-1", name: "hi.txt", mediaType: "text/plain", size: 5 });
    expect(info).toMatchObject({ kind: "DOCUMENT", localUrl: "blob:local" });
    expect(sourceOf(info)).toBe("blob:local");
    expect(sourceOf({ ...info, localUrl: undefined })).toBe("/attachments/a-1");
  });

  it("says why an upload was refused", () => {
    expect(refusalText("attachment-too-large", "Files of this kind may be at most 25 MiB")).toBe(
      "Files of this kind may be at most 25 MiB",
    );
    expect(refusalText("unsupported-media-type")).toMatch(/image or video/);
  });
});
