import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { BackendRejected, Unreachable } from "../capture/port";
import { builtInModes } from "../../dev/fake-backend";
import { Composer } from "./Composer";
import { dictationProblem, insertSpoken } from "./DictationButton";

describe("DictationButton", () => {
  it("puts what was said in at the cursor, with a space where it meets a word", () => {
    expect(insertSpoken("", "Call Anouk.", 0)).toEqual({ text: "Call Anouk.", cursor: 11 });
    expect(insertSpoken("Remind me to", "call Anouk", 12)).toEqual({ text: "Remind me to call Anouk", cursor: 23 });
    expect(insertSpoken("Buy milk.", "Then", 0)).toEqual({ text: "Then Buy milk.", cursor: 4 });
    expect(insertSpoken("Remind me ", "tomorrow", 10)).toEqual({ text: "Remind me tomorrow", cursor: 18 });
  });

  it("says why no text came, in the words of the backend where it gave them", () => {
    expect(dictationProblem(new DOMException("no", "NotAllowedError"))).toContain("microphone is not allowed");
    expect(dictationProblem(new Unreachable())).toContain("record it again");
    expect(dictationProblem(new BackendRejected("transcription-off", "Transcription is switched off under Features, Voice notes"))).toBe(
      "Transcription is switched off under Features, Voice notes",
    );
  });

  it("is in the composer only while the laptop can transcribe", () => {
    const props = { onCapture: async () => true, mode: "SPARRING", catalog: builtInModes(), onModeChange: () => {}, autoFocus: false, onHasTextChange: () => {} };
    expect(renderToStaticMarkup(<Composer {...props} />)).not.toContain("Speak into the message");
    expect(renderToStaticMarkup(<Composer {...props} transcribe={async () => "x"} />)).toContain('aria-label="Speak into the message"');
  });
});
