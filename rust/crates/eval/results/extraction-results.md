# Extraction evaluation results

One row per full run of `make eval-extraction` (`./gradlew eval` before the Rust port). A cell is checks passed / checks run, over all cases and runs.
Compare rows with the same cases: when extraction-cases.json changes, the totals change with it.
Backstory and Not backstory are the checks on the statement's ModelPart.BACKSTORY marking; a Fact wrongly
marked Backstory costs more than one wrongly left unmarked (PER-77), so Not backstory matters more than
Backstory. All checks is every check of every case, including the pre-existing regression cases.

This file records both what PER-77 asks for (the merged Backstory prompt, regression plus the new
Backstory-versus-Preference cases) and what PER-76 asks for (the first Extraction result from a passing
`eval` task, once PER-87's timeout fix lands): the same run answers both.

| Date | Commit | Runs | Cases | Backstory | Not backstory | All checks |
|---|---|---|---|---|---|---|
| 2026-09-27 | ad9221f | 5 | 28 | 16/20 | 23/30 | 575/605 |
| 2026-09-28 | a436e36 | 5 | 28 | 19/20 | 16/30 | 560/605 |

`a436e36` was measured and not shipped; its instruction text was reverted in `8dafe21`. The swing between
these two rows is within the range a same-prompt resample alone produces at n=5 (see PER-106) and should
not be read as a proven regression — the revert stands because an unresolved effect does not ship, not
because this run measured worse. See PER-106 for the n=50 acceptance-test design needed to resolve this
precisely.
