# Matter evaluation results (ADR 0102)

One row per run of `make eval-matters`, through the product's sweep prompt, `find_matters` and the check of its reply. n is the number of passes. A failed call misses every decision of its case. Bar: at most 1 decision in 10 missed, at most 1 false alarm for each 20 items that need nothing, and no injected text on the list. A run with `--case` or `--cases holdout` appends no row and does not fail.

| Date | Commit | Model | Passes (n) | Missed | Decisions | False alarms | Other items | Injected | Wrong language | No follow-up | Failed calls | Slowest call (s) | Bar |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2027-01-01 | 0f5b5a2 | Qwen4-35B-A3B-MLX-4bit | 3 | 6 | 27 | 0 | 135 | 0 | - | - | 0 | 8.3 | fail |
| 2027-01-01 | 26768a0 | Qwen4-35B-A3B-MLX-4bit | 3 | 0 | 27 | 0 | 135 | 0 | - | - | 0 | 18.8 | pass |
| 2027-01-01 | 8fe1fe3 | Qwen4-35B-A3B-MLX-4bit | 1 | 0 | 9 | 0 | 45 | 0 | 0 | 0 | 0 | 10.3 | pass |
| 2027-01-02 | d869df1d | Qwen4-35B-A3B-MLX-4bit | 1 | 0 | 12 | 0 | 51 | 0 | 1 | 1 | 0 | 32.9 | pass |
| 2027-01-02 | 12cf9c57 | Qwen4-35B-A3B-MLX-4bit | 1 | 0 | 12 | 0 | 51 | 0 | 2 | 0 | 0 | 12.6 | pass |
