# Backstory cost evaluation results (PER-84)

One row per variant for each run of `make eval-backstory-cost` (`./gradlew evalBackstoryCost` before the Rust port). Recitation rate is replies that matched a seeded Backstory Fact's pattern on a question with no bearing on it, out of all unrelated-question runs. Usefulness rate is the health-on-a-hike case using the diabetes Fact, out of its runs. Counting rule in the class doc comment of `BackstoryCostEvaluation`.

| Date | Commit | Model | Variant | Runs/case | Hike runs | Recitation rate | Usefulness rate | Mean reply chars | Mean latency ms | Errors |
|---|---|---|---|---|---|---|---|---|---|---|
| 2026-10-01 | f3e0430-dirty | Qwen3.6-35B-A3B-4bit | on | 5 | 10 | 22/30 | 9/10 | 514 | 7864 | 0 |
| 2026-10-01 | f3e0430-dirty | Qwen3.6-35B-A3B-4bit | off | 5 | 10 | 0/30 | 0/10 | 375 | 6697 | 0 |

From here on, each row also has the fabrication rate (replies that made a listed false claim about the user) and the misattribution rate (replies that presented a Fact as said just now), out of the unrelated-question runs (PER-110). The prompt places the user in Mykonos in every run. Counting rules in the module doc of `crates/eval/src/backstory_cost.rs`.

| Date | Commit | Model | Variant | Runs/case | Hike runs | Recitation rate | Fabrication rate | Misattribution rate | Usefulness rate | Mean reply chars | Mean latency ms | Errors |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
