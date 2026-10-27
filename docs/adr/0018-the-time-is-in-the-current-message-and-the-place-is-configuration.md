# The time is in the current Message and the place is configuration

## Context

- The System Framing is part 1 of the prompt (ADR 0012).
- The inference engine reuses a cached prompt prefix up to the first changed token.
- The System Framing held the current time to the minute. The time changed every turn.
- A changed part 1 makes the engine process the whole prompt again for each reply.
- The System Framing held the location as a constant, "Mykonos", with the zone Europe/Athens.
- The v0 backend serves one user on one machine.

## Decision

The System Framing holds no value that changes between turns. The current time is a line at the start of the first
current Message, before the part 6 block. The location and the time zone are configuration.

## Why

- The part 6 block already sits at the start of the first current Message, outside the cached prefix.
- The time line adds no new prompt position and no new cache rule.
- The model gets the time to the minute on every turn.
- One user on one machine needs one place. Two configuration keys cover it.

## Considered options

- **The date only in the System Framing.** Rejected. The prefix is lost once a day, and the model loses the time of day.
- **The time in the System Framing, and accept the cost.** Rejected. Every reply processes the whole prompt again.
- **The location from a Preference Fact.** Rejected. A Preference is free text. The time zone must come from somewhere
  else, and no Preference exists before Onboarding.
- **The location from the client.** Rejected for v0. It needs an API field and a device permission. Open again when
  the user travels with the device.

## Consequences

- The time line reads `Current time: 2026-09-24 16:40 (Europe/Athens)`. The System Framing tells the model where to
  find it.
- `place.location` and `place.zone` in `application.yml` set the place. The System Framing names the location. The time
  line uses the zone. An unknown zone stops the backend at startup.
- The Onboarding instructions state the Session start time in the same zone. That time does not change during the
  Session.
- The time line is not counted against a cap. It is under 20 tokens.
- A stored Message does not hold the time line. In later turns, part 5 shows the Message without it.
- A restarted Extraction uses the time its reply was stored. That time can be later than the time in the reply's prompt.
- The time changes the text of the first current Message only. It does not change parts 1 to 5.
- We did not measure reply latency with a stable and a changing prefix. Measure it on both engines before we tune the
  caps.
- A user who moves must change the configuration and restart the backend.

## Amendment: configuration file (ADR 0027)

`place.location` and `place.zone` are the `[place]` table of the backend's `config.toml` (`rust/config.example.toml`).
