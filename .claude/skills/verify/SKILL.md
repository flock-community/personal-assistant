---
name: verify
description: Check a change to the personal assistant by running the real backend and client and trying to break it, apart from the user's own assistant and data. Use before opening or updating a pull request that changes what the app does, and when asked whether something really works. Not for docs or tests alone.
user-invocable: true
---

# verify: run the real app and try to break the change

Passing tests are the start. Most browser tests use a fake backend, so they do not show that the backend does it too.

## 1. Run it

```bash
.claude/skills/verify/app.sh start     # fresh demo data; backend on 8099, client on 5399
.claude/skills/verify/app.sh restart   # after a change to the code, keeps the data
.claude/skills/verify/app.sh stop      # always, when done
```

It builds this checkout and runs it on copies of the mail, calendar, tasks and notes in `demo/`. If it does not build or
start, that is the result: report the error. Optional features start switched off; switch yours on under Features.

Stay off the user's own things, also when that leaves something unchecked:

- Ports 18080, 14173, 14174, 8090 and 5173, `~/.local/share/personal-assistant/`, any `personal-assistant.db`, the
  Keychain item and `~/.config/personal-assistant/`.
- `npm run e2e:real` binds 18080: run it in a cloud container only, never on the user's machine.
- Test a database migration with data from before the change: `start` on the base commit, add data, switch to the change,
  `restart`.

## 2. Use the change

Drive the client as the user would, with a throwaway script outside the repository that uses `browser.mjs` (its header
shows how). Look at the screenshots yourself. After each step compare what the screen says with what the backend
stored, for example `curl -s http://127.0.0.1:8099/tasks`. More requests are in `docs/agents/manual-e2e.md`. A step that
found no element tested nothing: fix the script first. A 404 for `/desktop/state` and `favicon.ico` is normal here. Use exact names: `/one/` also matches "Mark two done".

## 3. Try to break it

Pick what fits the change, at least three, and write down what you expect before you look:

- The same thing twice, a double click, two at once, and Undo after that.
- Reload or leave the view halfway. Stop the backend halfway (`kill` the second pid in `target/verify/pids`), then
  `restart`: what is still there?
- Empty, very long, Dutch, emoji, and text with `<b>` or quotes in it.
- The feature switched off, no data at all, a phone (390 x 844), another theme.
- Anything that acts: deny the approval, and check that nothing happened. Put an instruction in a mail or a note, and
  check that it is not followed.

## 4. Say which model answered

`app.sh` uses a **scripted** model that only echoes. It shows that the app handles an answer, never that a real model
gives a good one. A change to a prompt, a tool description or what the model is asked is therefore not verified by it.

For those, use the real model: `MODEL_URL=http://127.0.0.1:8000 .claude/skills/verify/app.sh start`, or the evaluation
that covers it (`make eval-<suite>`, the suites are `EVAL_SUITES` in the `Makefile`). On the user's machine this makes the
fans loud: **ask before every run**, and say how long it takes. Never start a second model server or stop theirs. Without a
yes or a real model, report "not tried on a real model" and add a `## Try it` section to the pull request.

## 5. Run the automated checks

Once, after the last edit: `make check` for Rust, `npm run check` in `client/`, and the browser tests in `client/e2e/` that
touch the change (`npx playwright test e2e/tasks.spec.ts`; CI does not run them).

- A failure is only "not from this change" after the same test fails on the base commit too. Seen on main in a cloud
  container on 2027-01-02: `a_folder_that_cannot_be_read...` in `pa-adapters`, which fails for root, and
  `e2e/capture.spec.ts` "sending from far up the transcript".
- "Executable doesn't exist" for the browser in a cloud container: make a folder with a link that has the version
  Playwright asks for, to the one in `/opt/pw-browsers`, and set `PLAYWRIGHT_BROWSERS_PATH` to that folder.

## 6. Report

Short, in this order, also in the pull request's `## Verification`:

1. Does it work: yes, no, or partly.
2. What you ran and what it showed, one line per attempt to break it, with what went wrong first.
3. Which model: scripted, or the real one by name.
4. What you did not check, such as the Mac app, Android or a real model.

Fix what you broke and run that step again. Report a bug that was already there; do not fix it along the way.
