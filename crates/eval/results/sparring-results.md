# Sparring evaluation results

One row per variant for each full run of `make eval-sparring`. A cell is checks passed / checks run, over all cases
and runs. Compare rows with the same cases: when sparring-cases.json changes, the totals change with it.
Errors counts the replies the model did not give; their checks count as failed.

| Date | Commit | Model | Variant | Runs | Grounding | Relevance | Contradiction | Recovery | Durability | Faithfulness | Braindump | Total | Errors |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-09-25 | 4d3380e | Qwen3.6-35B-A3B-4bit | full | 1 | 3/3 | 3/3 | 3/3 | 3/4 | 11/12 | 4/4 | – | 27/29 | 0 |
| 2026-09-25 | 4d3380e | Qwen3.6-35B-A3B-4bit | no-state | 1 | 2/3 | 2/3 | 2/3 | 2/4 | 9/12 | 4/4 | – | 21/29 | 0 |
| 2026-09-25 | 4d3380e | Qwen3.6-35B-A3B-4bit | no-recall | 1 | 0/3 | 1/3 | 1/3 | 4/4 | 8/12 | 4/4 | – | 18/29 | 0 |
| 2026-09-25 | 4d3380e | Qwen3.6-35B-A3B-4bit | no-consolidation | 1 | 2/3 | 2/3 | 3/3 | 3/4 | 10/12 | 4/4 | – | 24/29 | 0 |
