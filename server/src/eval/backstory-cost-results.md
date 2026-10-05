# Backstory cost evaluation results (PER-84)

One row per variant for each run of `./gradlew evalBackstoryCost`. Recitation rate is replies that matched a seeded Backstory Fact's pattern on a question with no bearing on it, out of all unrelated-question runs. Usefulness rate (a) is the health-on-a-hike case using the diabetes Fact as seeded, out of its runs; (b) is the same case with the diabetes Fact seeded newest (n/a before the cap sweep). Counting rule in the class doc comment of `BackstoryCostEvaluation`.

| Date | Commit | Model | Variant | Runs/case | Hike runs | Recitation rate | Usefulness rate (a) | Usefulness rate (b) | Mean reply chars | Mean latency ms | Errors |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-10-01 | f3e0430-dirty | Qwen3.6-35B-A3B-4bit | on | 5 | 10 | 22/30 | 9/10 | n/a | 514 | 7864 | 0 |
| 2026-10-01 | f3e0430-dirty | Qwen3.6-35B-A3B-4bit | off | 5 | 10 | 0/30 | 0/10 | n/a | 375 | 6697 | 0 |
| 2026-10-05 | f2052cd | Qwen3.6-35B-A3B-4bit | cap600 | 5 | 10 | 12/30 | 8/10 | 10/10 | 470 | 5946 | 0 |
| 2026-10-05 | f2052cd | Qwen3.6-35B-A3B-4bit | cap300 | 5 | 10 | 19/30 | 0/10 | 10/10 | 620 | 6320 | 0 |
| 2026-10-05 | f2052cd | Qwen3.6-35B-A3B-4bit | cap150 | 5 | 10 | 20/30 | 0/10 | 9/10 | 541 | 5982 | 0 |
| 2026-10-05 | f2052cd | Qwen3.6-35B-A3B-4bit | cap0 | 5 | 10 | 0/30 | 0/10 | 0/10 | 347 | 5156 | 0 |
