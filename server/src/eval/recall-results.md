# Recall evaluation results

One row per search and setting for each full run of `./gradlew evalRecall`. A cell is cases passed / cases, over
all cases of the kind, then in parentheses the mean number of unexpected Facts ranked above the expected ones: for
a case whose expected Facts did not all reach part 4, and for Abstention, that is everything in part 4.
Compare rows with the same cases: when recall-cases.json changes, the totals change with it.

| Date | Commit | Search | Limit | Min score | Max distance | Single fact | Multi-fact | Temporal | Knowledge update | Abstention | Topic shift | Cross-language | Backstory | Total |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-09-25 | 4ead9a3 | keyword | 50 | 0.0 | - | 6/7 (7.7) | 5/6 (5.7) | 2/6 (3.0) | 6/6 (1.5) | 1/6 (18.5) | 6/6 (1.7) | 2/6 (11.2) | - | 28/43 (7.0) |
| 2026-09-25 | 85faa53 | keyword | 50 | 0.0 | - | 6/7 (7.7) | 5/6 (5.7) | 2/6 (3.0) | 6/6 (1.5) | 1/6 (18.5) | 6/6 (1.7) | 2/6 (11.2) | 1/1 (0.0) | 29/44 (6.9) |
