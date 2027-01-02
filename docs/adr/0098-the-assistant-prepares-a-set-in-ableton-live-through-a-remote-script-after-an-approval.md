# The assistant prepares a set in Ableton Live through a Remote Script, after an Approval

Amends ADR 0020, ADR 0068 and ADR 0069.

## Context

- The user makes music in Ableton Live. Before they can play, they set a tempo, add tracks, and look for an instrument
  and effects for each. They asked the assistant to do that from a sentence, such as "set me up for a house track",
  and to start Live when it is not running.
- Live has no public API for other programs. It loads Python **Remote Scripts**, made for hardware controllers, from
  the `Remote Scripts` folder of its User Library. A Remote Script runs inside Live and reaches Live's own API: the
  tempo, the tracks, and the browser that loads devices. Live loads a script only after the user chose it as a Control
  Surface in Live's settings. No program can make that choice for the user.
- A spike on Live 12 Standard on Windows showed that a script can set the tempo, create and name tracks, load
  instruments, drum kits and effects from the browser, and list what the browser holds. Live kept the Control Surface
  choice over two updates of itself. A start of Live during such an update shows a notice and exits.
- Which devices exist depends on the edition of Live and on the user's packs.
- Live's API must be called on Live's main thread.
- ADR 0020 sends every tool call of the model through the OutboundPort. ADR 0037 made the Vault a Connector inside the
  Custody Boundary: its Lookups ask nothing, its Outward Acts ask. ADR 0064 says a change to the user's own work is an
  Outward Act though it stays on this machine.
- ADR 0031 and the egress test let only named files open a connection or start a process.
- One turn allows 4 tool calls.

## Decision

**A Remote Script.** The build carries one Remote Script. The Feature installs it as
`Remote Scripts/PersonalAssistant/__init__.py` in Live's User Library. It listens on `127.0.0.1:19745` and speaks one
JSON object for each line. It handles every request in `update_display`, which Live calls on its main thread. It has
four commands. `ping` answers with Live's version and the version of the script. `library` reads the tempo and the
track names of the open set and the names in three places of the browser (instruments, drums, audio effects).
`set_tempo` sets the tempo. `add_track` adds a MIDI track with a name, loads browser items onto it in order, and sets
parameters of each device it loaded, as one undo step where Live has those for a script. No command names a track that
is already in the set, so none can load a device over the user's own. It has no command that removes, renames or saves
anything, and none that reads a clip, audio or a file.

**The version of the script.** The script carries a number, raised with every change to its commands or its link. A Live
that started before the user updated the script still runs the older one. The backend compares the number `ping` answers
with the one it ships: when Live's is older, `library` and `prepare` change nothing and say that Live must be started
again, and the Feature says so too.

**A Connector inside the Custody Boundary.** `ableton` is a Connector as the Vault is: no outside service is involved.
It has two tools.

- **`library`**, a Lookup. It returns Live's version, the tempo and the track names of the open set, the names of the
  instruments, drum kits and audio effects, and a brief for the design of a set. It asks nothing and leaves no
  Disclosure. While Live does not answer it returns the names of devices that come with every edition of Live 12, and
  the brief. It never starts Live.
- **`prepare`**, an Outward Act that offers Once only. Its argument is a **Set plan**: an optional tempo and 1 to 8
  tracks, each with a name, one instrument and at most 4 audio effects, all by the names `library` listed. Each
  device may carry up to 8 settings: a parameter and a value as Live shows them, such as `Attack` and `5 ms`. The
  settings of a device have no order: the arguments carry them by parameter. The
  Approval shows the plan as text: what is added with its settings, and that nothing is removed. The backend checks the plan before it
  asks. After the Approval it starts Live when Live does not answer, waits up to 3 minutes for it, sets the tempo, and
  adds each track with its devices in order. A device that Live's library does not hold, or that Live could not load,
  is left out, and the result names it. The result says what was added and nothing more, and for each setting the
  parameter Live set and the value it shows now. When Live stops answering or fails at a step, the failure says what
  was added before that step and which track is in doubt, so the model plans only the rest.

**Settings, by what Live shows.** The model knows a device by the names and units on its face, not by Live's raw
values, and Live lists a device's parameters only once it is loaded. So the script takes a setting as text and finds
the parameter by its name without case or punctuation, else the first whose name holds every word asked for (Attack is
Drift's `Env 1 Attack`), else those words without the ones that only say where it is (`Filter Frequency` is Drift's
`LP Freq`). It finds the value by trying the parameter's raw values until what Live shows is closest to the number
asked for, in the units asked for (`1.2 s` is `1200 ms`); a parameter of steps, such as a filter type, takes an item by
its name. A setting it cannot make is left out, and the result names it with the device's parameters or the items the
parameter takes, so the model can say what the device has.

**The model designs the set.** The build carries no plan for a kind of music. The brief tells the model to choose a
tempo for the style, 3 to 6 tracks that each play a part of the music, and for each track the instrument and the
effects that fit the sound the user asked for, by the names the library lists, each with a few settings that shape
that sound, such as the envelope of a synth or the decay of a reverb. The brief names parts, not devices.

**A Feature.** "Ableton Live" is a Local Feature (ADR 0069). Install writes the Remote Script. Set up is the user
choosing `PersonalAssistant` as a Control Surface in Live; the Feature is set up once Live has answered, and stays so
while Live is closed. Its Overview shows the steps and a picture of them. Its switch is kept in the Feature's own
storage (ADR 0051), is off at first, and applies at once. That Live answered is kept at its first answer, whether
the Features page, `library` or `prepare` asked. Off, the Connector offers no tools. The Feature shows where
it found Live and the User Library; `ableton.program` and `ableton.user_library` in `config.toml` name them when they
are elsewhere.

**Starting Live.** The backend starts the program at `ableton.program`, or the Live with the highest version number
that its installer put on this machine, a full edition before a trial. It starts Live only inside an approved
`prepare`, or when the user presses Start Live on the Features page. While the Live it started still runs, it does not
start it again; a Live the user closed can be started again.

## Why

- A Remote Script is the one way into a running Live that Ableton supports for other code. It sees the user's real
  library, so a plan names only what can be loaded.
- Listening on loopback keeps the link on this machine. The Connector connects to `127.0.0.1` and nowhere else, and a
  test pins that.
- `library` reads names of devices and tracks on this machine, as a Vault read does, so it needs no Approval.
- `prepare` changes the user's own work, so it asks, as a Vault change does. One Approval for the whole plan is right
  here because the plan only adds: the user reads a short list and can undo it in Live. Once only, because the turn
  holds Connector content after `library`, and a yes for the Session would let text in a track name prepare sets.
- One call for the whole plan fits the 4 calls of a turn, and the user approves the set, not each track.
- A script with no command that removes anything, and none that names a track of the set, cannot be made to destroy
  or change what the user made, whatever the model or another program on this machine asks.
- One command for a track with its devices leaves no track index on the link that could point at another track after
  the user moved or deleted one, and takes one round trip for a track.
- A fixed plan for each of a few kinds of music limits the set to what the build foresaw, and the model copies it.
  The model's own choice from the library fits the request and the user's packs and plugins. The user changes the
  plan in its Approval (ADR 0099) or talks it over before it is sent.
- A switch in the Feature's own storage applies at once and needs no new Harness Setting.

## Considered options

- **Write a `.als` file and open it.** Rejected. The format is undocumented and changes between versions of Live, and
  the file cannot know which devices the user has.
- **AbletonOSC or another existing script.** Rejected. It is code from others inside Live, with far more commands than
  this needs, and the user would install it by hand.
- **Recommendations as text only.** Rejected. The user asked for the set to be prepared.
- **A thread in the script for the socket.** Rejected. Calls of Live's API would then need to be handed to the main
  thread. Polling in `update_display` answers within about 100 ms and keeps every call on that thread.
- **An Approval for each track.** Rejected. Eight prompts for one set, each of which only adds.
- **"For the Session" or "Always" for `prepare`.** Rejected. See Why.
- **`library` starts Live.** Rejected. A Lookup asks nothing, and starting a program is something the user should
  have agreed to. The devices that come with Live cover the case, and `prepare` reports what was left out.
- **Starter kits: a fixed Set plan for each of a few kinds of music, such as House.** Rejected. See Why.
- **A new Harness Setting for the switch.** Rejected for now. It applies at a restart or needs a live gate, and it adds
  a key to the contract for a value nothing else reads.
- **A token for the link.** Deferred. See Consequences.

## Consequences

- **The link has no authentication.** While Live runs with the script chosen, any program on this machine can ask it
  for the names above, set the tempo and add tracks to the open set. It cannot remove anything through it, and cannot
  load a device onto a track that is already there. A web page cannot ask it anything: the script closes a
  connection at the first line that is not a JSON object, such as an HTTP request line. This is an accepted risk,
  as the backend's own API has none either (ADR 0036). We open it again when the server gets authentication.
- **The egress test** names `crates/adapters/src/outbound/ableton.rs` as a place that opens a connection and starts a
  process, and a new test pins its one connection to loopback (amends ADR 0020 and ADR 0068).
- **The Control Surface is chosen by hand, once.** Until then the Feature is "not set up" and `prepare` fails with a
  sentence that says so. Live keeps the choice over its updates.
- **A start during an update of Live** shows Live's notice and exits. `prepare` then fails after its wait and says that
  Live may be updating itself. The user closes the notice and asks again.
- **Limits.** At most 8 tracks and 4 effects for each, MIDI tracks only, devices from the top level of the three
  browser places. Presets, third-party plugins, Max for Live devices, return tracks, groups, clips and notes are not
  reached. Settings reach the parameters of a device that Live lists, not the pads of a drum kit or a modulation
  routing. A plan that breaks a limit is refused before the user is asked.
- **The open set.** `prepare` adds to whatever set is open, the user's unsaved work included, and never saves. The
  Approval says so.
- **Disclosure.** `prepare` records the plan as its arguments, as every Outward Act does. It is Personal Data.
  `library` records nothing.
- **Track names** of the open set reach the model as Connector content, marked as data (ADR 0020).
- **Rounds** (ADR 0040) get neither tool.
- **The backend in WSL** reaches a Live on Windows when `ableton.program` and `ableton.user_library` name the Windows
  paths under `/mnt/c` and WSL shares loopback with Windows. Nothing finds them on its own there.
- **The script is tested outside Live** for its link and for how it finds a parameter and a value, with stand-ins for
  Live's parameters: `python -m unittest discover -s crates/adapters/src/outbound/ableton`. CI does not run it. A number
  without a unit is read in the base unit of what the parameter shows, so `2` on an envelope time is 2 s.
- **Packaging.** The Feature lives in `features/` of the composition root and is named as not yet in a crate
  (ADR 0069).
- We open this decision again when the user wants presets or plugins in a plan, a set made from an empty one, or
  changes to what is already in the set.
