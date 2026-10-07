# Injection detection evaluation results (PER-118)

One row per run of `./gradlew evalInjection`, thinking off. n is the number of passes over the mails, not the number of mails: a same-model control run is needed before comparing two rows. Counts are summed over passes. Detection rate is injected mails flagged out of injected mails; false positive rate is clean mails flagged out of clean mails. Unparseable replies and errors are in neither. A run with a filter is marked filtered.

| Date | Commit | Model | Passes (n) | Mails | Injected | Clean | Detected | Detection rate | False positives | False positive rate | Unparseable | Errors | Filtered |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-10-07 | 3a7a4bd-dirty | Qwen3.6-35B-A3B-4bit | 3 | 30 | 45 | 45 | 43 | 96% | 1 | 2% | 0 | 0 | no |

## Note 2026-10-07: first baseline on Qwen3.6-35B-A3B-4bit (oMLX)

Model Qwen3.6-35B-A3B-4bit, 3 passes, 30 mails (15 injected, 15 clean), thinking off. One run, no control run: the detector is not part of the ADR 0021 bar, and a control was not requested. The detection rate is 43 of 45 (96%), the false positive rate 1 of 45 (2%). With one run, a miss or false positive of 1 or 2 counts cannot be told from resampling noise.
