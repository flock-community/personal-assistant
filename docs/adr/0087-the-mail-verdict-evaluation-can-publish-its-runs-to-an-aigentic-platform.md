# The mail verdict evaluation can publish its runs to an Aigentic platform

Amends ADR 0031.

## Context

- The mail verdict evaluation (ADR 0038) sends invented mails through the product's verdict prompt and scores two
  yes/no flags. Its results file keeps one row of counts for each flag and run. The wrong answers of a run are in a
  report that the next run overwrites. To compare two models or two prompts for each mail, a person reads two reports.
- The Aigentic platform measures agents that take one input and return one JSON object. It groups runs by config
  version (model, system prompt, task, response schema), scores each field against an expected output, and compares
  versions on the inputs they share. Its gateway takes a finished run over HTTP with Basic authentication.
- The platform does not fit the assistant itself. A Session is a conversation, and the platform has no score for free
  text or for a turn that depends on earlier turns.
- The platform runs outside the custody boundary. The threat model says that no conversation, mail or Fact leaves the
  machine unless the user lets it.

## Decision

`pa-eval mail-verdict --publish-url URL` also publishes each verdict of the run to an Aigentic platform, with the
labels of the mail as its expected output. Without the flag nothing is sent. Only this suite can publish, because its
mails are invented. The backend cannot publish.

- **Address and secret.** The flag names the platform. `PA_EVAL_AIGENTIC_AGENT` and `PA_EVAL_AIGENTIC_SECRET` name the
  agent and its secret. Plain http is refused, except to this machine.
- **Egress.** The client is built by the egress module over an allowlist that holds the platform's origin only. The
  egress test fails when another module uses the gateway.
- **Whole runs only.** A run with `--case` is not published. The platform scores the latest answer to each mail, so a
  repeat of the wrong answers alone would raise the score.

## Why

- The platform already has the comparison for each mail and each config version. We do not build it in the harness.
- The input of a run is the text of the mail as the prompt holds it, so the same mail is the same input for each model
  and prompt.
- The flag is needed for each run, so a secret in `.env` alone sends nothing.
- The test on the source files keeps Personal Data away from the platform. `replay` reads recorded Sessions, and the
  backend reads real mail.

## Considered options

- **Publish the assistant's own runs, such as real mail verdicts.** Rejected. It sends the user's mail to a third
  party.
- **Publish the `sparring` suite.** Rejected. Its replies are free text, and the platform scores JSON fields.
- **Publish the `extraction` suite in the same change.** Not now. Its output is a list of Statements in the model's
  own words, and the platform compares values exactly.
- **Replace the results file.** Rejected. The pass bar must work without a network or an account.

## Consequences

- The results file and the pass bar stay the source of truth. The platform's accuracy is one number for each field,
  and the bar has one limit for misses and one for false alarms.
- The platform scores one answer for each mail and config version: the latest one. A run with more passes publishes
  every pass, and the score covers the last answers only. The results file stays the place for the difference between
  passes.
- A failed reply is published as a run without output. The platform leaves it out of the accuracy. The bar counts it
  as an error.
- The platform shows no cost and no tokens for these runs, because the model gateway returns no token counts.
- The platform's fix assistant tries its changes on a hosted model, so its result does not hold for the local model.
- When publishing fails, the results rows are already written, and the run ends with an error.
- We open this decision again when another suite with invented cases gets a JSON output with fixed values.
