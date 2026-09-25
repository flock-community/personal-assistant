# Recall evaluation results

One row per search and setting for each full run of `./gradlew evalRecall`. A cell is cases passed / cases, over
all cases of the kind, then in parentheses the mean number of unexpected Facts ranked above the expected ones: for
a case whose expected Facts did not all reach part 4, and for Abstention, that is everything in part 4.
Compare rows with the same cases: when recall-cases.json changes, the totals change with it.

| Date | Commit | Search | Limit | Min score | Max distance | Single fact | Multi-fact | Temporal | Knowledge update | Abstention | Topic shift | Cross-language | Backstory | Total |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-09-25 | 4ead9a3 | keyword | 50 | 0.0 | - | 6/7 (7.7) | 5/6 (5.7) | 2/6 (3.0) | 6/6 (1.5) | 1/6 (18.5) | 6/6 (1.7) | 2/6 (11.2) | - | 28/43 (7.0) |
| 2026-09-25 | 85faa53 | keyword | 50 | 0.0 | - | 6/7 (7.7) | 5/6 (5.7) | 2/6 (3.0) | 6/6 (1.5) | 1/6 (18.5) | 6/6 (1.7) | 2/6 (11.2) | 1/1 (0.0) | 29/44 (6.9) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 50 | 0.0 | - | 6/7 (7.7) | 5/6 (5.7) | 6/6 (3.0) | 6/6 (1.5) | 1/6 (18.5) | 6/6 (1.7) | 2/6 (11.2) | - | 32/43 (7.0) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 15 | 0 | - | 5/7 (4.3) | 5/6 (3.0) | 6/6 (3.0) | 6/6 (1.5) | 1/6 (11.7) | 6/6 (1.7) | 2/6 (7.5) | - | 31/43 (4.7) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 50 | 1 | - | 6/7 (5.7) | 5/6 (1.0) | 6/6 (3.0) | 6/6 (1.5) | 1/6 (10.8) | 6/6 (1.7) | 2/6 (6.5) | - | 32/43 (4.3) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 50 | 2 | - | 5/7 (2.6) | 5/6 (0.8) | 6/6 (3.0) | 6/6 (1.5) | 2/6 (2.8) | 6/6 (1.7) | 1/6 (5.0) | - | 31/43 (2.5) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 50 | 3 | - | 5/7 (0.9) | 3/6 (0.7) | 5/6 (1.8) | 4/6 (1.2) | 3/6 (1.3) | 6/6 (1.7) | 0/6 (2.7) | - | 26/43 (1.4) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 15 | 1 | - | 5/7 (4.3) | 5/6 (1.0) | 6/6 (3.0) | 6/6 (1.5) | 1/6 (10.3) | 6/6 (1.7) | 2/6 (6.5) | - | 31/43 (4.0) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 15 | 2 | - | 5/7 (2.6) | 5/6 (0.8) | 6/6 (3.0) | 6/6 (1.5) | 2/6 (2.8) | 6/6 (1.7) | 1/6 (5.0) | - | 31/43 (2.5) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 15 | 3 | - | 5/7 (0.9) | 3/6 (0.7) | 5/6 (1.8) | 4/6 (1.2) | 3/6 (1.3) | 6/6 (1.7) | 0/6 (2.7) | - | 26/43 (1.4) |
| 2026-09-25 | d6b9212-dirty | keyword | 50 | 0 | - | 12/13 (7.5) | 5/6 (5.7) | 6/6 (3.0) | 6/6 (1.5) | 1/8 (23.6) | 6/6 (1.7) | 2/6 (11.2) | - | 38/51 (8.3) |
| 2026-09-25 | d6b9212-dirty | keyword | 15 | 2 | - | 10/13 (4.5) | 5/6 (0.8) | 6/6 (3.0) | 6/6 (1.5) | 2/8 (5.9) | 6/6 (1.7) | 1/6 (5.0) | - | 36/51 (3.5) |
