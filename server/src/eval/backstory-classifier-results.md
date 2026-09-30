# Backstory classifier evaluation results

One row per full run of `./gradlew evalBackstoryClassifier`. notBackstory precision and backstory recall
are rates with 95% Wilson intervals over all Statements and runs of that direction (PER-106 comment
c229228d). Compare rows with the same cases: when backstory-classifier-cases.json changes, so does the base.

| Date | Commit | Runs | Cases | notBackstory precision | backstory recall |
|---|---|---|---|---|---|
| 2026-09-28 | 4f54706-dirty | 1 | 18 | 78.6% [52.4%, 92.4%] (n=14) | 50.0% [15.0%, 85.0%] (n=4) |
| 2026-09-30 | d5b9536 | 25 | 28 | 81.3% [77.5%, 84.5%] (n=475) | 68.4% [62.1%, 74.2%] (n=225) |
| 2026-09-30 | 1d0f24a | 25 | 28 | 78.9% [75.1%, 82.4%] (n=475) | 66.7% [60.3%, 72.5%] (n=225) |

**PER-109 decoding arms (2026-09-30, same 28-case corpus, same commit content for the classify path itself):**
the `d5b9536` row is oMLX's default decoding (temperature 1.0, top_p 0.95, no seed -- uncontrolled by this
codebase before `1d0f24a`). The `1d0f24a` row is greedy decoding (`-PbackstoryClassifier.temperature=0`, no
seed) -- confirmed deterministic on this server: every one of the 28 Statements gave the same boolean on all
25 repeats (0 mixed, vs. 5 of 28 mixed at temperature 1.0). notBackstory precision did not improve under
greedy (81.3%->78.9%); the Relation edge (own sibling) went from 10.0% to 0.0% -- its two mixed-under-sampling
Statements ("We moved to Utrecht last month.", "I have a younger brother called Milan.") each collapsed to
their majority-wrong answer, not the correct one. Full per-edge comparison: PER-109, PER-106.
