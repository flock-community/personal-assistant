import { useEffect, useId, useState, type FormEvent } from "react";
import { ANDROID_CHANGED, readPhoneSettings, type AndroidApp, type PhoneSettings, type SpeechPack, type Transcription } from "./android";

export const PACK_TEXT: Record<SpeechPack, string> = {
  installed: "The speech pack for this language is on the phone. The audio never leaves it.",
  downloading: "The speech pack for this language is downloading.",
  available: "The speech pack for this language is not on the phone yet. Voice notes are kept aside until it is.",
  unsupported: "This phone cannot transcribe this language on the device.",
  no_recogniser: "This phone has no on-device speech recognition. Transcribe on the laptop instead.",
};

/** The places a voice note becomes text (ADR 0035), under the app's keys. */
export const TRANSCRIPTIONS: [Transcription, string][] = [
  ["laptop", "On the laptop"],
  ["phone", "On this phone"],
];

function plural(count: number, one: string, other: string): string {
  return `${count} ${count === 1 ? one : other}`;
}

/** A row of a choice, the chosen one marked, as the theme control's. */
function Option({ label, chosen, onChoose }: { label: string; chosen: boolean; onChoose: () => void }) {
  return (
    <button type="button" aria-pressed={chosen} onClick={onChoose} className="hud-option">
      <span aria-hidden="true" className="option-pip" />
      {label}
    </button>
  );
}

/**
 * The settings of the phone the client runs on, in the Android app only (ADR 0038): the address of the assistant,
 * where a voice note becomes text (ADR 0035), and the voice notes that wait. They live in the app, not in the
 * backend, so they save on their own, at once, and show while the backend is unreachable.
 */
export function PhoneSettingsSection({ app, initial }: { app: AndroidApp; initial?: PhoneSettings }) {
  const [phone, setPhone] = useState<PhoneSettings | undefined>(() => initial ?? readPhoneSettings(app));
  const [address, setAddress] = useState(phone?.address ?? "");
  const [problem, setProblem] = useState<string | undefined>(undefined);
  const addressId = useId();

  useEffect(() => {
    const reread = () => setPhone(readPhoneSettings(app));
    window.addEventListener(ANDROID_CHANGED, reread);
    app.checkSpeechPack();
    return () => window.removeEventListener(ANDROID_CHANGED, reread);
  }, [app]);

  if (!phone) return null;

  function connect(event: FormEvent) {
    event.preventDefault();
    const refused = app.setAddress(address);
    setProblem(refused || undefined);
  }

  const onPhone = phone.transcription === "phone";
  const attention = phone.refused + phone.untranscribed;
  return (
    <section aria-label="This phone" className="settings-section">
      <h2 className="page-heading">This phone</h2>
      <p className="m-0 mb-2 text-sm text-muted">Saved in the app on this phone, at once. The laptop does not hold them.</p>

      {/* noValidate: the app says why it refused an address, not the browser's own check of a URL field. */}
      <form onSubmit={connect} noValidate className="flex w-full flex-col gap-1 py-2">
        <label className="hud-label" htmlFor={addressId}>
          Address of the assistant
        </label>
        <div className="flex gap-2">
          <input
            id={addressId}
            type="url"
            inputMode="url"
            autoCapitalize="off"
            spellCheck={false}
            value={address}
            onChange={(event) => {
              setAddress(event.target.value);
              setProblem(undefined);
            }}
            className="min-w-0 flex-1 rounded border border-line-soft bg-transparent px-2 py-1 font-mono text-sm"
          />
          <button type="submit" disabled={address.trim() === (phone.address ?? "")} className="hud-button flex-none">
            Connect
          </button>
        </div>
        {problem ? (
          <p role="alert" className="m-0 text-sm text-danger">
            {problem}
          </p>
        ) : (
          <p className="m-0 text-sm text-muted">The client loads from here, and voice notes go here.</p>
        )}
      </form>

      <div role="group" aria-label="Transcription" className="py-2">
        <p className="hud-label m-0 mb-1">Transcription of voice notes</p>
        {TRANSCRIPTIONS.map(([key, label]) => (
          <Option key={key} label={label} chosen={phone.transcription === key} onChoose={() => app.setTranscription(key)} />
        ))}
      </div>

      {onPhone && (
        <div role="group" aria-label="Language" className="py-2">
          <p className="hud-label m-0 mb-1">Language</p>
          {phone.languages.map((language) => (
            <Option
              key={language.tag}
              label={language.label}
              chosen={language.tag === phone.language}
              onChoose={() => app.setLanguage(language.tag)}
            />
          ))}
          <p
            role="status"
            className={`m-0 mt-1 text-sm ${
              phone.speechPack === "installed" || phone.speechPack === null
                ? "text-muted"
                : phone.speechPack === "available" || phone.speechPack === "downloading"
                  ? "text-pending"
                  : "text-danger"
            }`}
          >
            {phone.speechPack ? PACK_TEXT[phone.speechPack] : "Checking the speech pack…"}
          </p>
          {phone.speechPack === "available" && (
            <button type="button" onClick={() => app.downloadSpeechPack()} className="hud-button mt-2">
              Download
            </button>
          )}
        </div>
      )}

      <div className="flex flex-wrap items-center gap-2 py-2">
        <p className={`m-0 flex-1 text-sm ${phone.waiting > 0 ? "text-pending" : "text-muted"}`}>
          {phone.waiting > 0
            ? `${plural(phone.waiting, "voice note is", "voice notes are")} waiting on this phone.`
            : "No voice notes are waiting on this phone."}
          {attention > 0 && <span className="text-danger"> {plural(attention, "voice note needs", "voice notes need")} you on the Voice notes tab.</span>}
        </p>
        <button type="button" onClick={() => app.openVoiceNotes()} className="hud-button flex-none">
          Voice notes
        </button>
      </div>
    </section>
  );
}
