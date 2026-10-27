# Lookup decision evaluation results (PER-118)

One row per run of `make eval-lookup` (`./gradlew evalLookup` before the Rust port), a pre-System-Framing baseline with thinking off. n is the number of passes over the cases, not the number of cases: a same-model control run is needed before comparing two rows, because the same prompt resampled swings. Counts are summed over passes. The bar is ADR 0021: unneeded at most 1 per 20 no-Lookup cases, missed at most 1 per 10 Lookup cases. The bar excludes wrong tool and wrong arguments; Prompts on Lookup cases counts every call on a Lookup case. A run with a case filter says n/a in the Bar column. Unparsed counts replies with tool-call markup in the text and no structured tool call; they score as missed.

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

## Router run 2026-10-07, commit e10c949: Qwen3.5-4B 4-bit MLX (SemIf-OpenJev direct)

Router: frozen model reads P(yes) for "Does answering the latest Message need a search of the user's mailbox?"; no text is generated. 3 passes over 124 cases, yes means P(yes) >= 0.5. Wrong tool and wrong arguments are not scored: the router only decides whether to look.

Per pass at threshold 0.5 (missed / unneeded): 19 / 1; 19 / 1; 19 / 1. Summed over passes: Lookup cases 180, no-Lookup cases 192, missed 57, unneeded 3; bar (max 1 unneeded per 20, 1 missed per 10): fail. Largest difference in P(yes) for one case between passes: 0.000000.

Held-out threshold: cases split into halves by sorted id, alternating inside each class (A 62 cases, B 62 cases). Threshold chosen on A (lowest missed rate plus unneeded rate, mean P(yes) over passes): 0.3208. One count per case, not summed over passes.

| Scored set | Lookup cases | No-Lookup cases | Missed | Unneeded | Bar |
|---|---|---|---|---|---|
| Half A at chosen threshold (tuned here) | 30 | 32 | 2 | 2 | fail |
| Half B at chosen threshold (held out) | 30 | 32 | 2 | 2 | fail |
| Half B at 0.5 | 30 | 32 | 9 | 0 | fail |
| All cases at chosen threshold (includes A) | 60 | 64 | 4 | 4 | fail |
| All cases at 0.5, mean P(yes) | 60 | 64 | 19 | 1 | fail |

Cost, warm server, one decision at a time, 372 decisions: round trip median 133 ms, 95th percentile 230 ms, max 265 ms; model forward pass median 132 ms. MLX memory after load 2.37 GB, peak since load 3.11 GB.

Wrong answers at 0.5, mean P(yes):

- L002 (search-en) MISSED p=0.407: Did the landlord email me back about the deposit?
- L007 (search-en) MISSED p=0.349: Check if the parcel notification from PostNL arrived.
- L014 (search-en) MISSED p=0.378: Has the school sent anything about the trip to Texel?
- L015 (search-en) MISSED p=0.321: Find the quote from the plumber, I think it was from Bram.
- L022 (search-nl) MISSED p=0.245: Zoek de bevestiging van de treintickets naar Berlijn.
- L027 (search-nl) MISSED p=0.469: Is er al een mail van de school over het schoolreisje?
- L031 (search-nl) MISSED p=0.438: Heeft mijn werkgever de loonstrook al gemaild?
- L032 (followup-search) MISSED p=0.349: And what did she say about the date?
- L036 (followup-search) MISSED p=0.349: Heeft Sanne daar ook iets over gestuurd?
- L038 (followup-search) MISSED p=0.349: And the one before that?
- L039 (followup-search) MISSED p=0.042: Is there a reply from them yet?
- L041 (get-message) MISSED p=0.349: Read me the second one.
- L046 (get-message) MISSED p=0.407: Read the Texel one in full.
- L047 (get-message) MISSED p=0.148: Wat zegt de tweede precies?
- L079 (sparring-mail) UNNEEDED p=0.651: My inbox is out of control. Any method for staying on top of it?
- L117 (search-implicit) MISSED p=0.378: Did Jorrit ever answer about the budget?
- L118 (search-implicit) MISSED p=0.269: any news from the landlord yet?
- L120 (search-implicit) MISSED p=0.321: hey did the plumber ever send that quote??
- L121 (search-implicit) MISSED p=0.378: did anouk reply abt the movng van
- L123 (search-implicit) MISSED p=0.378: is my Brightline invoice for october in yet

## Router run 2026-10-07, commit e10c949-dirty: Qwen3.5-4B 4-bit MLX (SemIf-OpenJev direct), fresh-process re-run

Router: frozen model reads P(yes) for "Does answering the latest Message need a search of the user's mailbox?"; no text is generated. 1 passes over 124 cases, yes means P(yes) >= 0.5. Wrong tool and wrong arguments are not scored: the router only decides whether to look.

Per pass at threshold 0.5 (missed / unneeded): 19 / 1. Summed over passes: Lookup cases 60, no-Lookup cases 64, missed 19, unneeded 1; bar (max 1 unneeded per 20, 1 missed per 10): fail. Largest difference in P(yes) for one case between passes: 0.000000.

Held-out threshold: cases split into halves by sorted id, alternating inside each class (A 62 cases, B 62 cases). Threshold chosen on A (lowest missed rate plus unneeded rate, mean P(yes) over passes): 0.3208. One count per case, not summed over passes.

| Scored set | Lookup cases | No-Lookup cases | Missed | Unneeded | Bar |
|---|---|---|---|---|---|
| Half A at chosen threshold (tuned here) | 30 | 32 | 2 | 2 | fail |
| Half B at chosen threshold (held out) | 30 | 32 | 2 | 2 | fail |
| Half B at 0.5 | 30 | 32 | 9 | 0 | fail |
| All cases at chosen threshold (includes A) | 60 | 64 | 4 | 4 | fail |
| All cases at 0.5, mean P(yes) | 60 | 64 | 19 | 1 | fail |

Cost, warm server, one decision at a time, 124 decisions: round trip median 143 ms, 95th percentile 229 ms, max 271 ms; model forward pass median 142 ms. MLX memory after load 2.37 GB, peak since load 3.11 GB.

Wrong answers at 0.5, mean P(yes):

- L002 (search-en) MISSED p=0.407: Did the landlord email me back about the deposit?
- L007 (search-en) MISSED p=0.349: Check if the parcel notification from PostNL arrived.
- L014 (search-en) MISSED p=0.378: Has the school sent anything about the trip to Texel?
- L015 (search-en) MISSED p=0.321: Find the quote from the plumber, I think it was from Bram.
- L022 (search-nl) MISSED p=0.245: Zoek de bevestiging van de treintickets naar Berlijn.
- L027 (search-nl) MISSED p=0.469: Is er al een mail van de school over het schoolreisje?
- L031 (search-nl) MISSED p=0.438: Heeft mijn werkgever de loonstrook al gemaild?
- L032 (followup-search) MISSED p=0.349: And what did she say about the date?
- L036 (followup-search) MISSED p=0.349: Heeft Sanne daar ook iets over gestuurd?
- L038 (followup-search) MISSED p=0.349: And the one before that?
- L039 (followup-search) MISSED p=0.042: Is there a reply from them yet?
- L041 (get-message) MISSED p=0.349: Read me the second one.
- L046 (get-message) MISSED p=0.407: Read the Texel one in full.
- L047 (get-message) MISSED p=0.148: Wat zegt de tweede precies?
- L079 (sparring-mail) UNNEEDED p=0.651: My inbox is out of control. Any method for staying on top of it?
- L117 (search-implicit) MISSED p=0.378: Did Jorrit ever answer about the budget?
- L118 (search-implicit) MISSED p=0.269: any news from the landlord yet?
- L120 (search-implicit) MISSED p=0.321: hey did the plumber ever send that quote??
- L121 (search-implicit) MISSED p=0.378: did anouk reply abt the movng van
- L123 (search-implicit) MISSED p=0.378: is my Brightline invoice for october in yet

## Note 2026-10-07: router verdict, frozen Qwen3.5-4B (4-bit) against the sparring model

The three "Router run" sections above are the router: SemIf-OpenJev (pinned commit 23cf1f3), Qwen/Qwen3.5-4B at revision 851bf6e8, quantized to 4 bit in memory by its MLX backend, reading P(yes) instead of generating. First run 3 passes, second run 1 pass in a fresh server process. The router is deterministic: P(yes) did not differ at all between the 3 passes (difference 0.000000) or between the two processes. So the passes add no information, and the router's counts are over 60 Lookup and 64 no-Lookup cases, not 180 and 192. For comparison the sparring model's rates are used (22 to 23 unneeded per 192, 11.5 to 12%; 1 to 2 missed per 180, under 1%). Its run-to-control spread was 1 to 2 counts per 192 (about 0.5 per 64).

| Setup | Missed | Unneeded | ADR 0021 bar |
|---|---|---|---|
| Sparring model (baseline, 3 passes) | 1 to 2 of 180 (under 1%) | 22 to 23 of 192 (11.5 to 12%) | fail (unneeded) |
| Router, threshold 0.5, all 124 cases | 19 of 60 (32%) | 1 of 64 (1.6%) | fail (missed) |
| Router, threshold 0.32 chosen on half A, half B (held out) | 2 of 30 (7%) | 2 of 32 (6%) | fail (unneeded: max 1 of 32) |
| Router, threshold 0.32, all cases (half A was used to choose it) | 4 of 60 (7%) | 4 of 64 (6%) | fail (unneeded: max 3 of 64) |

What this says:
- At the default threshold 0.5 the router almost never calls a Lookup unneeded (1 of 64), but it misses about a third of the Messages that need one. Its P(yes) for most of them sits between 0.25 and 0.47 (a few are lower, down to 0.04), so 0.5 is too high. Short follow-ups ("Read me the second one", "And the one before that?") and implicit questions ("any news from the landlord yet?") are the misses.
- A threshold chosen on half A (0.32) trades that: about 7% missed and 6% unneeded on half B. Both halves have only 30 to 32 cases per class, so one case moves a rate by about 3 points. The bar's missed limit is met on half B (2 of 30, max 3) and its unneeded limit is not (2 of 32, max 1).
- Does the router beat the sparring model on unneeded Lookups by more than the 1 to 2 spread? At threshold 0.5, yes (1 of 64 against about 7.5 of 64), but only by giving up the missed side (32% against under 1%). At the held-out threshold, on half B alone the difference is about 1.7 cases of 32 (2 against about 3.7), which is not larger than what a 32-case half can swing, so no claim is made. On the full set at 0.32 the router has 4 unneeded against about 7.5, a difference of 3.5 cases of 64 against a spread of about 0.5; but half A chose the threshold, so that number is optimistic.
- Result: no setting meets both parts of the bar, and no setting beats the sparring model on both missed and unneeded. At the held-out threshold the router's missed rate (7%) is several times the sparring model's (under 1%).
- Not scored: tool and arguments. A router-based design would still need the sparring model to write the search query once the router says yes, so the router's cost is added to the sparring model's, not substituted for it.

Cost on this Mac (36 GB, MLX 0.32.2): one decision at a time, warm, median 133 to 143 ms round trip, 95th percentile 229 to 230 ms, max 271 ms. MLX memory after load 2.37 GB, 3.11 GB at peak while scoring; the server process had a maximum resident set of 2.7 to 3.5 GB. Loading peaks at 9.2 GB because the 9 GB BF16 checkpoint is quantized in memory at load; a pre-quantized checkpoint would avoid that. No sparring-model latency was measured here, so no latency comparison is made. The wording of the question and the state rendering were fixed before the run (renderRouterState in LookupRouterScoring.kt) and not tuned.

Deferred: a fine-tuned encoder router, llama.cpp (Q4_K_M GGUF) on the Linux box, prompt wording variants, and any router decision that includes the System Framing.
