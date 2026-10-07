# Lookup decision evaluation results (PER-118)

One row per run of `./gradlew evalLookup`, a pre-System-Framing baseline with thinking off. n is the number of passes over the cases, not the number of cases: a same-model control run is needed before comparing two rows, because the same prompt resampled swings. Counts are summed over passes. The bar is ADR 0021: unneeded at most 1 per 20 no-Lookup cases, missed at most 1 per 10 Lookup cases. The bar excludes wrong tool and wrong arguments; Prompts on Lookup cases counts every call on a Lookup case. A run with a case filter says n/a in the Bar column. Unparsed counts replies with tool-call markup in the text and no structured tool call; they score as missed.

| Date | Commit | Model | Passes (n) | Cases | Lookup cases | No-Lookup cases | Missed | Unneeded | Wrong tool | Wrong arguments | Prompts on Lookup cases | Unparsed | Errors | Bar |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-10-07 | 3a7a4bd | Qwen3.6-35B-A3B-4bit | 3 | 124 | 180 | 192 | 2 | 23 | 5 | 6 | 178/180 | 0 | 0 | fail |
| 2026-10-07 | 3a7a4bd | Qwen3.6-35B-A3B-4bit | 3 | 124 | 180 | 192 | 1 | 22 | 7 | 5 | 179/180 | 1 | 0 | fail |

## Note 2026-10-07: first baseline on Qwen3.6-35B-A3B-4bit (oMLX), run and control

Model Qwen3.6-35B-A3B-4bit, 3 passes, commit 3a7a4bd, thinking off. The second row is the control: same model, same prompt, run again.

| | Run | Control | Spread |
|---|---|---|---|
| Missed (of 180 Lookup cases) | 2 | 1 | 1 |
| Unneeded (of 192 no-Lookup cases) | 23 | 22 | 1 |
| Wrong tool | 5 | 7 | 2 |
| Wrong arguments | 6 | 5 | 1 |
| Unparsed tool calls | 0 | 1 | 1 |
| Prompts on Lookup cases | 178/180 | 179/180 | 1 |

Bar (ADR 0021): missed is 1 to 2 per 180, under 1 per 10, so that part passes. Unneeded is 22 to 23 per 192 (about 12%), against at most 1 per 20 (5%), so that part fails. Both rows say fail.

The spread between run and control is 1 to 2 counts on every column, so differences of that size are noise. The unneeded rate is far above the bar in both runs, and that result does not depend on the spread.
