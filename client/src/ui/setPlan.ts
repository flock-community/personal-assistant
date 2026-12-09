/**
 * The plan of a set in Ableton Live as the Approval card lets the user change it (ADR 0077, ADR 0078). Pure, so it is
 * testable without React. The backend checks the changed plan again; these checks only keep the Allow button honest.
 */

/** A parameter of a device and its value, both as Live shows them on the device: `Attack` and `5 ms`. */
export interface Setting {
  parameter: string;
  value: string;
}

/** A device by the name the library lists, with the settings Live gives it once it is loaded. */
export interface DevicePlan {
  name: string;
  settings: Setting[];
}

export interface TrackPlan {
  name: string;
  instrument: DevicePlan;
  effects: DevicePlan[];
}

/** Which device of a track: its instrument, or the effect at that place in the chain. */
export type DeviceAt = "instrument" | number;

export interface SetPlan {
  /** Beats a minute; absent keeps the tempo of the set. */
  tempo?: number;
  tracks: TrackPlan[];
}

/** What `GET /approvals/{id}/editor` offers for `ableton_prepare`: the names of Live's library and the limits of a plan. */
export interface SetEditor {
  kind: "ableton-set";
  /** False while Live does not answer: the lists are empty then. */
  live: boolean;
  instruments: string[];
  drums: string[];
  effects: string[];
  maxTracks: number;
  maxEffects: number;
  maxNameChars: number;
  maxSettings: number;
  maxValueChars: number;
  minTempo: number;
  maxTempo: number;
}

const strings = (value: unknown): string[] | undefined =>
  Array.isArray(value) && value.every((item) => typeof item === "string") ? value : undefined;

/** The editor data of a Set plan, or undefined when it is for another editor or not readable. */
export function parseSetEditor(data: string): SetEditor | undefined {
  try {
    const value = JSON.parse(data) as Record<string, unknown>;
    const [instruments, drums, effects] = [strings(value.instruments), strings(value.drums), strings(value.effects)];
    const numbers = ["maxTracks", "maxEffects", "maxNameChars", "maxSettings", "maxValueChars", "minTempo", "maxTempo"] as const;
    if (value.kind !== "ableton-set" || !instruments || !drums || !effects) return undefined;
    if (!numbers.every((key) => typeof value[key] === "number")) return undefined;
    return {
      kind: "ableton-set",
      live: value.live === true,
      instruments,
      drums,
      effects,
      maxTracks: value.maxTracks as number,
      maxEffects: value.maxEffects as number,
      maxNameChars: value.maxNameChars as number,
      maxSettings: value.maxSettings as number,
      maxValueChars: value.maxValueChars as number,
      minTempo: value.minTempo as number,
      maxTempo: value.maxTempo as number,
    };
  } catch {
    return undefined;
  }
}

export const plainDevice = (name: string): DevicePlan => ({ name, settings: [] });

/** A device as the model wrote it: its name, or an object with its name and settings. */
function parseDevice(value: unknown): DevicePlan | undefined {
  if (typeof value === "string") return plainDevice(value);
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const device = value as Record<string, unknown>;
  if (Object.keys(device).some((key) => key !== "name" && key !== "settings")) return undefined;
  if (typeof device.name !== "string") return undefined;
  if (device.settings === undefined || device.settings === null) return plainDevice(device.name);
  if (typeof device.settings !== "object" || Array.isArray(device.settings)) return undefined;
  const settings: Setting[] = [];
  for (const [parameter, setting] of Object.entries(device.settings as Record<string, unknown>)) {
    if (typeof setting !== "string" && typeof setting !== "number") return undefined;
    settings.push({ parameter, value: String(setting) });
  }
  return { name: device.name, settings };
}

/** `Reverb (Decay Time 2.4 s, Dry/Wet 25 %)`, or the name alone. */
export function describeDevice(device: DevicePlan): string {
  if (device.settings.length === 0) return device.name;
  return `${device.name} (${device.settings.map((setting) => `${setting.parameter} ${setting.value}`).join(", ")})`;
}

/** The plan the model wrote, or undefined when its shape is not one the editor can show in full. */
export function parseSetPlan(argumentsJson: string): SetPlan | undefined {
  try {
    const value = JSON.parse(argumentsJson) as Record<string, unknown>;
    const known = new Set(["tempo", "tracks"]);
    if (Object.keys(value).some((key) => !known.has(key))) return undefined;
    if (value.tempo !== undefined && typeof value.tempo !== "number") return undefined;
    if (!Array.isArray(value.tracks)) return undefined;
    const tracks: TrackPlan[] = [];
    for (const track of value.tracks as Record<string, unknown>[]) {
      if (typeof track !== "object" || track === null) return undefined;
      if (Object.keys(track).some((key) => !["name", "instrument", "effects"].includes(key))) return undefined;
      if (track.effects !== undefined && !Array.isArray(track.effects)) return undefined;
      const effects = ((track.effects as unknown[] | undefined) ?? []).map(parseDevice);
      const instrument = parseDevice(track.instrument);
      if (typeof track.name !== "string" || !instrument || effects.some((effect) => !effect)) return undefined;
      tracks.push({ name: track.name, instrument, effects: effects as DevicePlan[] });
    }
    return value.tempo === undefined ? { tracks } : { tempo: value.tempo, tracks };
  } catch {
    return undefined;
  }
}

/** A device as the arguments carry it: its name alone while it has no settings. */
const deviceArgument = (device: DevicePlan) =>
  device.settings.length === 0
    ? device.name
    : { name: device.name, settings: Object.fromEntries(device.settings.map((setting) => [setting.parameter, setting.value])) };

/** The arguments of `ableton_prepare` for a plan, keys sorted as the backend writes them. */
export function planArguments(plan: SetPlan): string {
  const tracks = plan.tracks.map((track) => ({
    effects: track.effects.map(deviceArgument),
    instrument: deviceArgument(track.instrument),
    name: track.name,
  }));
  return JSON.stringify(plan.tempo === undefined ? { tracks } : { tempo: plan.tempo, tracks });
}

/** The same plan, whatever the order of keys or an empty list of effects left out. */
export function samePlan(a: SetPlan, b: SetPlan): boolean {
  return planArguments(a) === planArguments(b);
}

/** Why Live would refuse the plan, as a sentence for the user, or undefined when it keeps to the limits. */
export function planProblem(plan: SetPlan, editor: SetEditor): string | undefined {
  if (plan.tracks.length === 0) return "Keep at least one track.";
  if (plan.tracks.length > editor.maxTracks) return `At most ${editor.maxTracks} tracks.`;
  if (plan.tempo !== undefined && !(plan.tempo >= editor.minTempo && plan.tempo <= editor.maxTempo)) {
    return `The tempo is ${editor.minTempo} to ${editor.maxTempo} BPM.`;
  }
  for (const track of plan.tracks) {
    const name = track.name.trim();
    if (!name) return "Every track needs a name.";
    if ([...name].length > editor.maxNameChars) return `A track name is at most ${editor.maxNameChars} characters.`;
    if (/[/\\]/.test(name) || [...name].some((c) => c.charCodeAt(0) < 32)) return `"${name}" has a character Live cannot take.`;
    if (!track.instrument.name) return `Choose an instrument for ${name}.`;
    if (track.effects.length > editor.maxEffects) return `At most ${editor.maxEffects} effects on ${name}.`;
    for (const device of [track.instrument, ...track.effects]) {
      if (device.settings.length > editor.maxSettings) return `At most ${editor.maxSettings} settings on ${device.name}.`;
      const parameters = device.settings.map((setting) => setting.parameter.trim().toLowerCase());
      if (new Set(parameters).size < parameters.length) return `${device.name} has a parameter twice.`;
      for (const setting of device.settings) {
        if (!setting.parameter.trim()) return `Name the parameter of each setting on ${device.name}.`;
        if (!setting.value.trim()) return `Give ${setting.parameter.trim()} on ${device.name} a value.`;
        if ([...setting.parameter.trim()].length > editor.maxNameChars) return `A parameter is at most ${editor.maxNameChars} characters.`;
        if ([...setting.value.trim()].length > editor.maxValueChars) return `A value is at most ${editor.maxValueChars} characters.`;
      }
    }
  }
  return undefined;
}

/** True when the name is in Live's library, so the device loads; a kit by its name without `.adg`. */
export function inLibrary(name: string, names: string[]): boolean {
  return names.some((known) => known.toLowerCase() === name.toLowerCase());
}

/** The plan with each device name spelled as the library lists it, as Live matches names without regard to case. */
export function inLibrarySpelling(plan: SetPlan, editor: SetEditor): SetPlan {
  const spelled = (name: string, names: string[]) => names.find((known) => known.toLowerCase() === name.toLowerCase()) ?? name;
  return {
    ...plan,
    tracks: plan.tracks.map((track) => ({
      ...track,
      instrument: { ...track.instrument, name: spelled(track.instrument.name, [...editor.instruments, ...editor.drums]) },
      effects: track.effects.map((effect) => ({ ...effect, name: spelled(effect.name, editor.effects) })),
    })),
  };
}

const withTrack = (plan: SetPlan, index: number, change: (track: TrackPlan) => TrackPlan): SetPlan => ({
  ...plan,
  tracks: plan.tracks.map((track, i) => (i === index ? change(track) : track)),
});

export const renameTrack = (plan: SetPlan, index: number, name: string): SetPlan =>
  withTrack(plan, index, (track) => ({ ...track, name }));

/** Another instrument, with none of the settings of the one it replaces: those were for that device. */
export const setInstrument = (plan: SetPlan, index: number, instrument: string): SetPlan =>
  withTrack(plan, index, (track) => ({ ...track, instrument: plainDevice(instrument) }));

export const removeEffect = (plan: SetPlan, index: number, effect: number): SetPlan =>
  withTrack(plan, index, (track) => ({ ...track, effects: track.effects.filter((_, i) => i !== effect) }));

export const addEffect = (plan: SetPlan, index: number, effect: string): SetPlan =>
  withTrack(plan, index, (track) => ({ ...track, effects: [...track.effects, plainDevice(effect)] }));

/** The list with the item at `from` one place earlier (-1) or later (1); the same list at either end. */
function moved<T>(items: T[], from: number, by: -1 | 1): T[] {
  const to = from + by;
  if (from < 0 || from >= items.length || to < 0 || to >= items.length) return items;
  const next = [...items];
  [next[from], next[to]] = [next[to] as T, next[from] as T];
  return next;
}

/** A track one place up (-1) or down (1) in the plan: Live adds the tracks in this order. */
export const moveTrack = (plan: SetPlan, index: number, by: -1 | 1): SetPlan => ({
  ...plan,
  tracks: moved(plan.tracks, index, by),
});

/** An effect one place earlier (-1) or later (1) in the chain of its track. */
export const moveEffect = (plan: SetPlan, index: number, effect: number, by: -1 | 1): SetPlan =>
  withTrack(plan, index, (track) => ({ ...track, effects: moved(track.effects, effect, by) }));

const withDevice = (plan: SetPlan, index: number, at: DeviceAt, change: (device: DevicePlan) => DevicePlan): SetPlan =>
  withTrack(plan, index, (track) =>
    at === "instrument"
      ? { ...track, instrument: change(track.instrument) }
      : { ...track, effects: track.effects.map((effect, i) => (i === at ? change(effect) : effect)) },
  );

/** Changes the parameter or the value of a setting of a device. */
export const changeSetting = (plan: SetPlan, index: number, at: DeviceAt, setting: number, change: Partial<Setting>): SetPlan =>
  withDevice(plan, index, at, (device) => ({
    ...device,
    settings: device.settings.map((current, i) => (i === setting ? { ...current, ...change } : current)),
  }));

export const removeSetting = (plan: SetPlan, index: number, at: DeviceAt, setting: number): SetPlan =>
  withDevice(plan, index, at, (device) => ({ ...device, settings: device.settings.filter((_, i) => i !== setting) }));

/** An empty setting at the end, for the user to name a parameter and give it a value. */
export const addSetting = (plan: SetPlan, index: number, at: DeviceAt): SetPlan =>
  withDevice(plan, index, at, (device) => ({ ...device, settings: [...device.settings, { parameter: "", value: "" }] }));

export const removeTrack = (plan: SetPlan, index: number): SetPlan => ({
  ...plan,
  tracks: plan.tracks.filter((_, i) => i !== index),
});

/** True when the library lists something a new track can play: without it, a new track could not be allowed. */
export const canAddTrack = (plan: SetPlan, editor: SetEditor): boolean =>
  plan.tracks.length < editor.maxTracks && editor.instruments.length + editor.drums.length > 0;

/** A new track at the end, named after its place, with the first instrument of the library, or its first drum kit. */
export function addTrack(plan: SetPlan, editor: SetEditor): SetPlan {
  const taken = new Set(plan.tracks.map((track) => track.name.toLowerCase()));
  let number = plan.tracks.length + 1;
  while (taken.has(`track ${number}`)) number++;
  return { ...plan, tracks: [...plan.tracks, { name: `Track ${number}`, instrument: plainDevice(editor.instruments[0] ?? editor.drums[0] ?? ""), effects: [] }] };
}

/** The tempo from the field: empty keeps the set's tempo. */
export function setTempo(plan: SetPlan, field: string): SetPlan {
  const { tempo: _, ...rest } = plan;
  const value = Number(field);
  return field.trim() === "" || Number.isNaN(value) ? rest : { ...rest, tempo: value };
}
