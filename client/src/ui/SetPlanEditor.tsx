import { useId } from "react";
import {
  addEffect,
  addSetting,
  addTrack,
  canAddTrack,
  changeSetting,
  type DeviceAt,
  type DevicePlan,
  inLibrary,
  moveEffect,
  moveTrack,
  removeEffect,
  removeSetting,
  removeTrack,
  renameTrack,
  setInstrument,
  setTempo,
  type SetEditor,
  type SetPlan,
} from "./setPlan";

/** A device name the library does not list: Live would leave it out, so the editor says so where it shows it. */
function Missing() {
  return (
    <span className="set-missing" title="Not in this Live's library: it would be left out">
      not in library
    </span>
  );
}

/** Moves a track or an effect one place: up and down for a track, earlier and later in the chain for an effect. */
function Move({
  what,
  labels,
  first,
  last,
  disabled,
  onMove,
}: {
  what: string;
  labels: [string, string];
  first: boolean;
  last: boolean;
  disabled: boolean;
  onMove: (by: -1 | 1) => void;
}) {
  return (
    <span className="set-move">
      <button
        type="button"
        aria-label={`Move ${what} ${labels[0]}`}
        title={`Move ${labels[0]}`}
        disabled={disabled || first}
        onClick={() => onMove(-1)}
        className="set-move-button"
      >
        ↑
      </button>
      <button
        type="button"
        aria-label={`Move ${what} ${labels[1]}`}
        title={`Move ${labels[1]}`}
        disabled={disabled || last}
        onClick={() => onMove(1)}
        className="set-move-button"
      >
        ↓
      </button>
    </span>
  );
}

/**
 * The settings of one device, each a parameter and its value as Live shows them, for the user to change, remove or
 * add to. The parameter is free text: Live lists a device's parameters only once it is loaded.
 */
function DeviceSettings({
  device,
  label,
  max,
  disabled,
  onChange,
}: {
  device: DevicePlan;
  label: string;
  max: number;
  disabled: boolean;
  onChange: (change: { at: number; parameter?: string; value?: string } | { remove: number } | "add") => void;
}) {
  return (
    <span role="group" aria-label={`Settings of ${label}`} className="set-settings">
      {device.settings.map((setting, at) => (
        <span key={at} className="set-setting">
          <input
            aria-label={`Parameter ${at + 1} of ${label}`}
            value={setting.parameter}
            placeholder="parameter"
            size={Math.max(setting.parameter.length, 6)}
            disabled={disabled}
            onChange={(event) => onChange({ at, parameter: event.target.value })}
            className="set-param"
          />
          <input
            aria-label={`${setting.parameter || "Value"} of ${label}`}
            value={setting.value}
            placeholder="value"
            size={Math.max(setting.value.length, 4)}
            disabled={disabled}
            onChange={(event) => onChange({ at, value: event.target.value })}
            className="set-value"
          />
          <button
            type="button"
            aria-label={`Remove ${setting.parameter || "this setting"} from ${label}`}
            disabled={disabled}
            onClick={() => onChange({ remove: at })}
            className="device-chip-remove"
          >
            ×
          </button>
        </span>
      ))}
      {device.settings.length < max && (
        <button
          type="button"
          aria-label={`Add a setting to ${label}`}
          disabled={disabled}
          onClick={() => onChange("add")}
          className="set-add-setting"
        >
          + setting
        </button>
      )}
    </span>
  );
}

/**
 * The plan of `ableton_prepare` in the Approval card, for the user to change before allowing it (ADR 0078): the tempo,
 * and per track its name, its instrument and its audio effects, chosen from what this Live's library holds, each with
 * the settings it gets. Tracks and effects can be moved, and an effect can be on a track twice. Every change is the user's; nothing here reaches the model until the user allows the plan.
 */
export function SetPlanEditor({
  plan,
  editor,
  onChange,
  disabled,
}: {
  plan: SetPlan;
  editor: SetEditor;
  onChange: (plan: SetPlan) => void;
  disabled: boolean;
}) {
  const tempoId = useId();
  const library = [...editor.instruments, ...editor.drums];
  return (
    <div className="set-editor mb-3" aria-label="The plan for Live">
      {!editor.live && (
        <p className="m-0 mb-2 text-sm text-muted">
          Live does not answer now, so its library cannot be listed. You can still remove what you do not want.
        </p>
      )}
      <div className="mb-3 flex items-center gap-2">
        <label htmlFor={tempoId} className="hud-label m-0">
          Tempo
        </label>
        <input
          id={tempoId}
          type="number"
          inputMode="decimal"
          min={editor.minTempo}
          max={editor.maxTempo}
          step="any"
          value={plan.tempo ?? ""}
          placeholder="as set"
          disabled={disabled}
          onChange={(event) => onChange(setTempo(plan, event.target.value))}
          className="hud-input set-tempo"
        />
        <span className="text-sm text-muted">BPM</span>
      </div>
      <ol className="set-tracks m-0 p-0">
        {plan.tracks.map((track, index) => {
          const full = track.effects.length >= editor.maxEffects;
          const trackLabel = track.name || `track ${index + 1}`;
          const settings = (device: DevicePlan, at: DeviceAt) => (
            <DeviceSettings
              device={device}
              label={`${device.name || "the instrument"} on ${trackLabel}`}
              max={editor.maxSettings}
              disabled={disabled}
              onChange={(change) =>
                onChange(
                  change === "add"
                    ? addSetting(plan, index, at)
                    : "remove" in change
                      ? removeSetting(plan, index, at, change.remove)
                      : changeSetting(plan, index, at, change.at, {
                          ...(change.parameter !== undefined && { parameter: change.parameter }),
                          ...(change.value !== undefined && { value: change.value }),
                        }),
                )
              }
            />
          );
          return (
            <li key={index} className="set-track">
              <div className="flex flex-wrap items-center gap-2">
                <input
                  aria-label={`Name of track ${index + 1}`}
                  value={track.name}
                  maxLength={editor.maxNameChars}
                  disabled={disabled}
                  onChange={(event) => onChange(renameTrack(plan, index, event.target.value))}
                  className="hud-input set-track-name"
                />
                <select
                  aria-label={`Instrument of ${track.name || `track ${index + 1}`}`}
                  value={track.instrument.name}
                  disabled={disabled}
                  onChange={(event) => onChange(setInstrument(plan, index, event.target.value))}
                  className="hud-input set-instrument"
                >
                  {!inLibrary(track.instrument.name, library) && (
                    <option value={track.instrument.name}>{track.instrument.name || "Choose…"}</option>
                  )}
                  {editor.instruments.length > 0 && (
                    <optgroup label="Instruments">
                      {editor.instruments.map((name) => (
                        <option key={name} value={name}>
                          {name}
                        </option>
                      ))}
                    </optgroup>
                  )}
                  {editor.drums.length > 0 && (
                    <optgroup label="Drum kits">
                      {editor.drums.map((name) => (
                        <option key={name} value={name}>
                          {name}
                        </option>
                      ))}
                    </optgroup>
                  )}
                </select>
                {editor.live && !inLibrary(track.instrument.name, library) && <Missing />}
                <span className="ml-auto" />
                <Move
                  what={`track ${track.name || index + 1}`}
                  labels={["up", "down"]}
                  first={index === 0}
                  last={index === plan.tracks.length - 1}
                  disabled={disabled}
                  onMove={(by) => onChange(moveTrack(plan, index, by))}
                />
                <button
                  type="button"
                  aria-label={`Remove track ${track.name || index + 1}`}
                  title="Remove this track"
                  disabled={disabled || plan.tracks.length === 1}
                  onClick={() => onChange(removeTrack(plan, index))}
                  className="set-remove"
                >
                  ×
                </button>
              </div>
              {track.instrument.name && <div className="set-device-settings mt-1.5">{settings(track.instrument, "instrument")}</div>}
              <div className="set-chain mt-2 flex flex-col gap-1.5">
                {track.effects.length === 0 && (
                  <span className="text-sm text-muted">
                    <span aria-hidden="true" className="set-arrow">
                      →{" "}
                    </span>
                    no effects
                  </span>
                )}
                {track.effects.map((effect, position) => (
                  <div key={`${effect.name}-${position}`} className="set-effect flex flex-wrap items-center gap-1.5">
                    <span aria-hidden="true" className="set-arrow">
                      →
                    </span>
                    <span className="device-chip" data-missing={editor.live && !inLibrary(effect.name, editor.effects) ? true : undefined}>
                      {effect.name}
                      <button
                        type="button"
                        aria-label={`Remove ${effect.name} from ${trackLabel}`}
                        disabled={disabled}
                        onClick={() => onChange(removeEffect(plan, index, position))}
                        className="device-chip-remove"
                      >
                        ×
                      </button>
                    </span>
                    {track.effects.length > 1 && (
                      <Move
                        what={`${effect.name} on ${trackLabel}`}
                        labels={["earlier", "later"]}
                        first={position === 0}
                        last={position === track.effects.length - 1}
                        disabled={disabled}
                        onMove={(by) => onChange(moveEffect(plan, index, position, by))}
                      />
                    )}
                    {settings(effect, position)}
                  </div>
                ))}
                {editor.effects.length > 0 && (
                  <select
                    aria-label={`Add an effect to ${trackLabel}`}
                    value=""
                    disabled={disabled || full}
                    title={full ? `At most ${editor.maxEffects} effects` : undefined}
                    onChange={(event) => event.target.value && onChange(addEffect(plan, index, event.target.value))}
                    className="hud-input set-add-effect self-start"
                  >
                    <option value="">+ effect</option>
                    {editor.effects.map((name) => (
                      <option key={name} value={name}>
                        {name}
                      </option>
                    ))}
                  </select>
                )}
              </div>
            </li>
          );
        })}
      </ol>
      <button
        type="button"
        disabled={disabled || !canAddTrack(plan, editor)}
        title={
          plan.tracks.length >= editor.maxTracks
            ? `At most ${editor.maxTracks} tracks`
            : canAddTrack(plan, editor)
              ? undefined
              : "Live's library is not listed now, so a new track would have no instrument"
        }
        onClick={() => onChange(addTrack(plan, editor))}
        className="hud-button hud-button-quiet mt-2"
      >
        + Track
      </button>
    </div>
  );
}
