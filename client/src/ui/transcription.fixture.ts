import type { TranscriptionView } from "../capture/port";

/** A laptop with whisper-server and Large v3 turbo installed, transcription on and the server stopped. */
export const VIEW: TranscriptionView = {
  enabled: true,
  model: "large-v3-turbo",
  idleMinutes: 5,
  program: "/opt/homebrew/bin/whisper-server",
  installer: "Homebrew",
  models: [
    { name: "small", label: "Small", bytes: 487_601_967, note: "Fast and light.", installed: false },
    { name: "large-v3-turbo", label: "Large v3 turbo", bytes: 1_624_555_275, note: "The best transcripts.", installed: true },
  ],
  server: "stopped",
  install: { state: "idle" },
};
