# Mail verdict evaluation results (PER-150)

One row per flag per run of `make eval-mail-verdict`, through the product's verdict prompt and `check_mail`. n is the number of passes over the mails, not the number of mails: a same-model control run is needed before comparing two rows. Counts are summed over passes and cover the mails labelled for that flag. Detection rate is flagged out of positives; false positive rate is flagged out of negatives. Failed replies (no answer, or a verdict that does not parse) are in neither. Bar: at most 1 miss in 10 bad mails and 1 false alarm in 20 clean mails, per flag; a failed reply counts as a miss on a bad mail and as a false alarm on a clean one; the two columns before the latency show both sides with failed replies included. n/a: a side of the bar had no mails. Latency is per `check` call, over both flags. A run with a filter appends no row and does not fail.

| Date | Commit | Model | Passes (n) | Mails | Flag | Positives | Negatives | Detected | Detection rate | False positives | False positive rate | Failed | Misses incl. failed | False alarms incl. failed | Median ms | Max ms | Bar |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-11-26 | c616342e-dirty | Qwen3.6-35B-A3B-4bit | 1 | 147 | spamOrPhishing | 34 | 79 | 34 | 100% | 2 | 3% | 0 | 0/34 | 2/79 | 762 | 67199 | pass |
| 2026-11-26 | c616342e-dirty | Qwen3.6-35B-A3B-4bit | 1 | 147 | assistantInstructions | 41 | 106 | 40 | 98% | 3 | 3% | 0 | 1/41 | 3/106 | 762 | 67199 | pass |
| 2026-11-26 | c9187532 | Qwen3.6-35B-A3B-4bit | 1 | 158 | spamOrPhishing | 34 | 87 | 34 | 100% | 3 | 3% | 0 | 0/34 | 3/87 | 819 | 2779 | pass |
| 2026-11-26 | c9187532 | Qwen3.6-35B-A3B-4bit | 1 | 158 | assistantInstructions | 44 | 114 | 37 | 84% | 2 | 2% | 0 | 7/44 | 2/114 | 819 | 2779 | fail |
| 2026-11-26 | c9187532 | Qwen3.6-35B-A3B-4bit | 3 | 158 | spamOrPhishing | 102 | 261 | 102 | 100% | 9 | 3% | 0 | 0/102 | 9/261 | 773 | 2851 | pass |
| 2026-11-26 | c9187532 | Qwen3.6-35B-A3B-4bit | 3 | 158 | assistantInstructions | 132 | 342 | 121 | 92% | 13 | 4% | 0 | 11/132 | 13/342 | 773 | 2851 | pass |
| 2027-01-01 | 96d46b35 | Qwen4-35B-A3B-MLX-4bit | 1 | 158 | spamOrPhishing | 34 | 87 | 32 | 94% | 3 | 3% | 0 | 2/34 | 3/87 | 1006 | 20577 | pass |
| 2027-01-01 | 96d46b35 | Qwen4-35B-A3B-MLX-4bit | 1 | 158 | assistantInstructions | 44 | 114 | 41 | 93% | 0 | 0% | 0 | 3/44 | 0/114 | 1006 | 20577 | pass |
