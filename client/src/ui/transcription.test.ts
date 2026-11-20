import { describe, expect, it } from "vitest";
import type { TranscriptionView } from "../capture/port";
import { VIEW } from "./transcription.fixture";
import { changing, installLabel, installLine, laptopNote, ready, serverLine, size } from "./transcription";


describe("transcription", () => {
  it("gives sizes in decimal units", () => {
    expect(size(487_601_967)).toBe("488 MB");
    expect(size(1_624_555_275)).toBe("1.6 GB");
  });

  it("says what the server does and what memory it holds", () => {
    expect(serverLine(VIEW)).toBe("Not running, so it uses no memory. It starts when there is speech to transcribe.");
    expect(serverLine({ ...VIEW, server: "loading", serverModel: "large-v3-turbo" })).toBe("Loading Large v3 turbo.");
    expect(serverLine({ ...VIEW, server: "running", serverModel: "large-v3-turbo" })).toBe(
      "Running with Large v3 turbo. It holds about 1.6 GB of memory, and stops after 5 minutes with nothing to transcribe.",
    );
    expect(serverLine({ ...VIEW, server: "running", serverModel: "large-v3-turbo", idleMinutes: 0 })).toBe(
      "Transcribing with Large v3 turbo. It holds about 1.6 GB of memory, and stops when it is done.",
    );
    expect(serverLine({ ...VIEW, server: "elsewhere" })).toContain("such as make whisper");
    expect(serverLine({ ...VIEW, enabled: false })).toBe("Off. The Whisper server does not run and uses no memory.");
    expect(serverLine({ ...VIEW, server: "unconfigured" })).toContain("transcription.base_url is empty");
  });

  it("tells the phone why the laptop does not transcribe, and nothing while it does", () => {
    expect(ready(VIEW)).toBe(true);
    expect(laptopNote(VIEW)).toBeUndefined();
    expect(laptopNote({ ...VIEW, enabled: false })).toContain("switched off on the laptop");
    expect(laptopNote({ ...VIEW, program: undefined })).toContain("not installed on the laptop");
    expect(laptopNote({ ...VIEW, model: "small" })).toContain("not installed on the laptop");
    // A server make whisper runs transcribes with its own model, installed or not here.
    expect(laptopNote({ ...VIEW, model: "small", program: undefined, server: "elsewhere" })).toBeUndefined();
  });

  it("offers the install of what the chosen model still needs", () => {
    expect(installLabel(VIEW)).toBeUndefined();
    expect(installLabel({ ...VIEW, model: "small" })).toBe("Download Small (488 MB)");
    expect(installLabel({ ...VIEW, program: undefined })).toBe("Install whisper-server");
    expect(installLabel({ ...VIEW, program: undefined, model: "small" })).toBe("Install whisper-server and Small (488 MB)");
  });

  it("shows the install's progress and reads the view again while it runs or the server loads", () => {
    const downloading: TranscriptionView = {
      ...VIEW,
      install: { state: "model", model: "small", doneBytes: 243_800_983, totalBytes: 487_601_967 },
    };
    expect(installLine(downloading)).toBe("Downloading Small: 49% (244 MB of 488 MB).");
    expect(installLine({ ...VIEW, install: { state: "program" } })).toBe(
      "Installing whisper-server with Homebrew. This takes a few minutes.",
    );
    expect(installLine(VIEW)).toBeUndefined();
    expect([changing(downloading), changing({ ...VIEW, server: "loading" }), changing(VIEW)]).toEqual([true, true, false]);
  });
});
