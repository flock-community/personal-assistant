/**
 * Records speech in a conversation for Whisper on the laptop (ADR 0061). The samples stay in the page's memory and
 * leave it once, as a WAV file of 16 kHz mono 16-bit PCM: what whisper-server reads without ffmpeg (ADR 0056).
 */

export const WHISPER_RATE = 16_000;

/** The longest recording: about 19 MB of WAV, well under the 64 MiB the route takes. */
export const MAX_SECONDS = 10 * 60;

export interface Recording {
  /** Stops the microphone and gives the WAV file of what was said. */
  stop(): Promise<Blob>;
  /** Stops the microphone and drops what was recorded. */
  cancel(): void;
}

/** Whether this page can record: a secure context with a microphone API. */
export function canRecord(): boolean {
  return typeof navigator !== "undefined" && typeof navigator.mediaDevices?.getUserMedia === "function" && typeof AudioContext !== "undefined";
}

/** Starts recording. Rejects when the user or the system refuses the microphone. */
export async function startRecording(): Promise<Recording> {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true },
  });
  const context = new AudioContext();
  const source = context.createMediaStreamSource(stream);
  // ScriptProcessorNode needs no module file, and every WebView the client runs in has it.
  const processor = context.createScriptProcessor(4096, 1, 1);
  const chunks: Float32Array[] = [];
  let length = 0;
  const limit = MAX_SECONDS * context.sampleRate;
  processor.onaudioprocess = (event) => {
    if (length >= limit) return;
    const samples = new Float32Array(event.inputBuffer.getChannelData(0));
    chunks.push(samples);
    length += samples.length;
  };
  source.connect(processor);
  processor.connect(context.destination);

  const release = () => {
    processor.disconnect();
    source.disconnect();
    for (const track of stream.getTracks()) track.stop();
    void context.close();
  };
  return {
    async stop() {
      release();
      const all = new Float32Array(length);
      let at = 0;
      for (const chunk of chunks) {
        all.set(chunk, at);
        at += chunk.length;
      }
      chunks.length = 0;
      return new Blob([encodeWav(downsample(all, context.sampleRate, WHISPER_RATE), WHISPER_RATE)], { type: "audio/wav" });
    },
    cancel() {
      release();
      chunks.length = 0;
    },
  };
}

/** `samples` at `to` Hz, each output sample the mean of the input samples it covers. */
export function downsample(samples: Float32Array, from: number, to: number): Float32Array {
  if (from === to) return samples;
  const ratio = from / to;
  const out = new Float32Array(Math.floor(samples.length / ratio));
  for (let i = 0; i < out.length; i++) {
    const start = Math.floor(i * ratio);
    const end = Math.min(samples.length, Math.max(start + 1, Math.floor((i + 1) * ratio)));
    let sum = 0;
    for (let j = start; j < end; j++) sum += samples[j]!;
    out[i] = sum / (end - start);
  }
  return out;
}

/** A WAV file of mono 16-bit PCM at `rate` Hz. */
export function encodeWav(samples: Float32Array, rate: number): ArrayBuffer {
  const buffer = new ArrayBuffer(44 + samples.length * 2);
  const view = new DataView(buffer);
  const text = (at: number, value: string) => {
    for (let i = 0; i < value.length; i++) view.setUint8(at + i, value.charCodeAt(i));
  };
  text(0, "RIFF");
  view.setUint32(4, 36 + samples.length * 2, true);
  text(8, "WAVE");
  text(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  text(36, "data");
  view.setUint32(40, samples.length * 2, true);
  for (let i = 0; i < samples.length; i++) {
    const clamped = Math.max(-1, Math.min(1, samples[i]!));
    view.setInt16(44 + i * 2, clamped < 0 ? clamped * 0x8000 : clamped * 0x7fff, true);
  }
  return buffer;
}
