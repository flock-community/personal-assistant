import { describe, expect, it } from "vitest";
import {
  addEffect,
  addSetting,
  addTrack,
  canAddTrack,
  changeSetting,
  describeDevice,
  inLibrarySpelling,
  moveEffect,
  moveTrack,
  parseSetEditor,
  parseSetPlan,
  planArguments,
  planProblem,
  plainDevice,
  removeEffect,
  removeSetting,
  removeTrack,
  renameTrack,
  samePlan,
  setInstrument,
  setTempo,
  type SetEditor,
} from "./setPlan";

const editor: SetEditor = {
  kind: "ableton-set",
  live: true,
  instruments: ["Drift", "Operator"],
  drums: ["909 Core Kit"],
  effects: ["Reverb", "Delay", "Saturator"],
  maxTracks: 3,
  maxEffects: 2,
  maxNameChars: 10,
  maxSettings: 2,
  maxValueChars: 8,
  minTempo: 20,
  maxTempo: 999,
};

const modelPlan = '{"tempo":122,"tracks":[{"effects":["saturator"],"instrument":"909 core kit","name":"Drums"},{"instrument":"Drift","name":"Bass"}]}';

describe("the plan of a set in the Approval card", () => {
  it("reads the editor data, and nothing that is for another editor or misses a list", () => {
    expect(parseSetEditor(JSON.stringify(editor))).toEqual(editor);
    expect(parseSetEditor(JSON.stringify({ ...editor, kind: "other" }))).toBeUndefined();
    expect(parseSetEditor(JSON.stringify({ ...editor, effects: undefined }))).toBeUndefined();
    expect(parseSetEditor("not json")).toBeUndefined();
  });

  it("reads the model's plan, and refuses a shape it could not show in full", () => {
    expect(parseSetPlan(modelPlan)).toEqual({
      tempo: 122,
      tracks: [
        { name: "Drums", instrument: plainDevice("909 core kit"), effects: [plainDevice("saturator")] },
        { name: "Bass", instrument: plainDevice("Drift"), effects: [] },
      ],
    });
    expect(parseSetPlan('{"tracks":[]}')).toEqual({ tracks: [] });
    expect(parseSetPlan('{"tracks":[],"clips":1}')).toBeUndefined();
    expect(parseSetPlan('{"tracks":[{"name":"A","instrument":"Drift","volume":3}]}')).toBeUndefined();
    expect(parseSetPlan('{"tempo":"fast","tracks":[]}')).toBeUndefined();
  });

  it("spells devices as the library does, so an unchanged plan is the same plan", () => {
    const original = inLibrarySpelling(parseSetPlan(modelPlan)!, editor);
    expect(original.tracks[0]).toEqual({ name: "Drums", instrument: plainDevice("909 Core Kit"), effects: [plainDevice("Saturator")] });
    expect(samePlan(original, { ...original })).toBe(true);
    expect(samePlan(original, renameTrack(original, 1, "Sub"))).toBe(false);
  });

  it("writes the arguments with sorted keys and leaves the tempo out when the field is empty", () => {
    const plan = parseSetPlan(modelPlan)!;
    expect(planArguments(plan)).toBe(
      '{"tempo":122,"tracks":[{"effects":["saturator"],"instrument":"909 core kit","name":"Drums"},{"effects":[],"instrument":"Drift","name":"Bass"}]}',
    );
    expect(planArguments(setTempo(plan, ""))).not.toContain("tempo");
    expect(setTempo(plan, "124.5").tempo).toBe(124.5);
  });

  it("changes a track's devices and the list of tracks", () => {
    let plan = inLibrarySpelling(parseSetPlan(modelPlan)!, editor);
    plan = addEffect(plan, 1, "Reverb");
    plan = removeEffect(plan, 0, 0);
    plan = setInstrument(plan, 1, "Operator");
    plan = addTrack(plan, editor);
    expect(plan.tracks).toEqual([
      { name: "Drums", instrument: plainDevice("909 Core Kit"), effects: [] },
      { name: "Bass", instrument: plainDevice("Operator"), effects: [plainDevice("Reverb")] },
      { name: "Track 3", instrument: plainDevice("Drift"), effects: [] },
    ]);
    expect(removeTrack(plan, 0).tracks.map((t) => t.name)).toEqual(["Bass", "Track 3"]);
  });

  it("moves a track and an effect one place, and leaves the first and the last where they are", () => {
    let plan = inLibrarySpelling(parseSetPlan(modelPlan)!, editor);
    plan = addEffect(plan, 0, "Reverb");
    expect(moveTrack(plan, 1, -1).tracks.map((t) => t.name)).toEqual(["Bass", "Drums"]);
    expect(moveTrack(plan, 0, 1).tracks.map((t) => t.name)).toEqual(["Bass", "Drums"]);
    expect(moveTrack(plan, 0, -1)).toEqual(plan);
    expect(moveTrack(plan, 1, 1)).toEqual(plan);
    expect(moveEffect(plan, 0, 1, -1).tracks[0]!.effects.map((e) => e.name)).toEqual(["Reverb", "Saturator"]);
    expect(moveEffect(plan, 0, 1, 1)).toEqual(plan);
    expect(moveEffect(plan, 0, 0, 1).tracks[1]).toEqual(plan.tracks[1]);
  });

  it("takes the same effect on a track twice, as the model may plan it", () => {
    const plan = addEffect(inLibrarySpelling(parseSetPlan(modelPlan)!, editor), 0, "Saturator");
    expect(plan.tracks[0]!.effects).toEqual([plainDevice("Saturator"), plainDevice("Saturator")]);
    expect(planProblem(plan, editor)).toBeUndefined();
  });

  it("offers a new track only while the library lists something it can play and the plan has room", () => {
    const plan = inLibrarySpelling(parseSetPlan(modelPlan)!, editor);
    expect(canAddTrack(plan, editor)).toBe(true);
    expect(canAddTrack(addTrack(plan, editor), editor)).toBe(false);
    expect(canAddTrack(plan, { ...editor, live: false, instruments: [], drums: [] })).toBe(false);
    const kitsOnly = { ...editor, instruments: [] };
    expect(canAddTrack(plan, kitsOnly)).toBe(true);
    expect(addTrack(plan, kitsOnly).tracks[2]!.instrument).toEqual(plainDevice("909 Core Kit"));
  });

  it("says why Live would refuse a plan, and nothing for one within the limits", () => {
    const plan = inLibrarySpelling(parseSetPlan(modelPlan)!, editor);
    expect(planProblem(plan, editor)).toBeUndefined();
    expect(planProblem({ tracks: [] }, editor)).toBe("Keep at least one track.");
    expect(planProblem(addTrack(addTrack(plan, editor), editor), editor)).toBe("At most 3 tracks.");
    expect(planProblem(setTempo(plan, "5"), editor)).toBe("The tempo is 20 to 999 BPM.");
    expect(planProblem(renameTrack(plan, 0, " "), editor)).toBe("Every track needs a name.");
    expect(planProblem(renameTrack(plan, 0, "Kick/Snare"), editor)).toBe('"Kick/Snare" has a character Live cannot take.');
    expect(planProblem(renameTrack(plan, 0, "Eleven chars"), editor)).toBe("A track name is at most 10 characters.");
    expect(planProblem(addEffect(addEffect(plan, 0, "Reverb"), 0, "Delay"), editor)).toBe("At most 2 effects on Drums.");
    expect(planProblem(setInstrument(plan, 0, ""), editor)).toBe("Choose an instrument for Drums.");
  });

  it("reads the settings of a device, writes them back, and keeps a device without settings a name", () => {
    const withSettings =
      '{"tracks":[{"effects":[{"name":"Reverb","settings":{"Decay Time":"2.4 s","Dry/Wet":25}},"Delay"],"instrument":{"name":"Drift","settings":{"Attack":"5 ms"}},"name":"Bass"}]}';
    const plan = parseSetPlan(withSettings)!;
    expect(plan.tracks[0]!.instrument).toEqual({ name: "Drift", settings: [{ parameter: "Attack", value: "5 ms" }] });
    expect(plan.tracks[0]!.effects[0]!.settings[1]).toEqual({ parameter: "Dry/Wet", value: "25" });
    expect(describeDevice(plan.tracks[0]!.effects[0]!)).toBe("Reverb (Decay Time 2.4 s, Dry/Wet 25)");
    expect(describeDevice(plan.tracks[0]!.effects[1]!)).toBe("Delay");
    expect(planArguments(plan)).toBe(withSettings.replace('"Dry/Wet":25', '"Dry/Wet":"25"'));
    expect(planArguments(removeSetting(plan, 0, "instrument", 0))).toContain('"instrument":"Drift"');

    expect(parseSetPlan('{"tracks":[{"name":"A","instrument":{"name":"Drift","settings":["Attack"]}}]}')).toBeUndefined();
    expect(parseSetPlan('{"tracks":[{"name":"A","instrument":{"name":"Drift","volume":1}}]}')).toBeUndefined();
    expect(parseSetPlan('{"tracks":[{"name":"A","instrument":"Drift","effects":[{"settings":{}}]}]}')).toBeUndefined();
  });

  it("changes, adds and removes the settings of a device, and a new instrument starts without the old one's", () => {
    let plan = parseSetPlan('{"tracks":[{"name":"Bass","instrument":{"name":"Drift","settings":{"Attack":"5 ms"}},"effects":["Reverb"]}]}')!;
    plan = changeSetting(plan, 0, "instrument", 0, { value: "20 ms" });
    plan = addSetting(plan, 0, 0);
    plan = changeSetting(plan, 0, 0, 0, { parameter: "Dry/Wet", value: "30 %" });
    expect(plan.tracks[0]!.instrument.settings).toEqual([{ parameter: "Attack", value: "20 ms" }]);
    expect(plan.tracks[0]!.effects[0]!.settings).toEqual([{ parameter: "Dry/Wet", value: "30 %" }]);
    expect(setInstrument(plan, 0, "Operator").tracks[0]!.instrument).toEqual(plainDevice("Operator"));
  });

  it("says why Live would refuse the settings of a device", () => {
    const plan = parseSetPlan('{"tracks":[{"name":"Bass","instrument":{"name":"Drift","settings":{"Attack":"5 ms"}}}]}')!;
    expect(planProblem(plan, editor)).toBeUndefined();
    const empty = addSetting(plan, 0, "instrument");
    expect(planProblem(empty, editor)).toBe("Name the parameter of each setting on Drift.");
    expect(planProblem(changeSetting(empty, 0, "instrument", 1, { parameter: "Release" }), editor)).toBe("Give Release on Drift a value.");
    expect(planProblem(changeSetting(empty, 0, "instrument", 1, { parameter: "attack", value: "1 ms" }), editor)).toBe(
      "Drift has a parameter twice.",
    );
    expect(planProblem(changeSetting(plan, 0, "instrument", 0, { value: "123456789" }), editor)).toBe("A value is at most 8 characters.");
    expect(planProblem(addSetting(addSetting(plan, 0, "instrument"), 0, "instrument"), editor)).toBe("At most 2 settings on Drift.");
  });
});
