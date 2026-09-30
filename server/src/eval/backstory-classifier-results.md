# Backstory classifier evaluation results

One row per full run of `./gradlew evalBackstoryClassifier`. notBackstory precision and backstory recall
are rates with 95% Wilson intervals over all Statements and runs of that direction (PER-106 comment
c229228d). Compare rows with the same cases: when backstory-classifier-cases.json changes, so does the base.

| Date | Commit | Runs | Cases | notBackstory precision | backstory recall |
|---|---|---|---|---|---|
| 2026-09-28 | 4f54706-dirty | 1 | 18 | 78.6% [52.4%, 92.4%] (n=14) | 50.0% [15.0%, 85.0%] (n=4) |
| 2026-09-30 | d5b9536 | 25 | 28 | 81.3% [77.5%, 84.5%] (n=475) | 68.4% [62.1%, 74.2%] (n=225) |
