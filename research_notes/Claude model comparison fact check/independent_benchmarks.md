# Independent (non-Anthropic) benchmarks: Sonnet 4.6 vs Opus 4.8 vs Opus 5.5 (plus Opus 5 / Sonnet 5)

Research date: 2026-09-28. **Access caveat:** every primary site tried (artificialanalysis.ai, vals.ai, metr.org, labs.scale.com, tbench.ai, aider.chat, livebench.ai, epoch.ai, os-world.github.io, lmarena.ai, benchlm.ai, morphllm.com, officechai.com) was blocked by the egress proxy for both curl and WebFetch. **Every number below was seen only in a WebSearch result snippet or search-engine summary, not read on the page.** The report writer should treat all of them as needing verification on the page itself. Nothing here is estimated. Values marked "inference" are arithmetic on snippet figures and are labelled as such.

## Summary table (all snippet-only)

| Benchmark (version) | Sonnet 4.6 | Opus 4.8 | Opus 5.5 | Opus 5 / Sonnet 5 | Effort | Harness / notes | Date | Source |
|---|---|---|---|---|---|---|---|---|
| AA Intelligence Index **v4.3.2** (current pages) | not found for max on v4.3.2 (non-reasoning low effort: "23 (estimated)") | **42** (Adaptive Reasoning, max) | **58** (max with fallback); low 42 / med 51 / high 54 / xhigh 56 | Opus 5: **51** (max) | max unless stated | AA's own harness; Opus 5.5 run "with fallback" (Anthropic safeguard routing) | pages current as of Sep 2026 | [AA Opus 5.5](https://artificialanalysis.ai/models/claude-opus-5-5), [AA 4.8 vs 4.6 comparison](https://artificialanalysis.ai/models/comparisons/claude-opus-4-8-vs-claude-sonnet-4-6-non-reasoning-low-effort), [AA Opus 5](https://artificialanalysis.ai/models/claude-opus-5) |
| AA Intelligence Index, **launch-time (older versions)** | 51 (Feb 2026 launch, an older index version) | 61.4 (launch, pre-v4.3) | n/a | Sonnet 5: 53 at launch ("+6 over Sonnet 4.6") | max | **NOT comparable with v4.3.2 figures** | various | [AA X post, Opus 4.8](https://x.com/ArtificialAnlys/status/2060117582120976868), [AA X post, Sonnet 5](https://x.com/ArtificialAnlys/status/2072062592923930666), [AA Sonnet 4.6 article](https://artificialanalysis.ai/articles/sonnet-4-6-everything-you-need-to-know) |
| AA Terminal-Bench 4.0 | not found | not found | **59.6%** | Opus 5: about 48.6% (inference from "+11 points over Opus 5") | max with fallback | AA harness | Sep 2026 | [AA Opus 5.5 article](https://artificialanalysis.ai/articles/claude-opus-5-5) via search snippet; [Van Data Team](https://vandatateam.com/blog/claude-opus-5-5-benchmarks) |
| Vals Terminal-Bench 4.0 | not found | not found | **61.62%** (#1) | n/a | not stated | Vals harness | Sep 2026 | [Vals Opus 5.5](https://www.vals.ai/models/anthropic_claude-opus-5-5) |
| Vals Index | **60.07%**, $3.04/test | **70.36%**, $10.22/test | **69.69%**, $22.30/test, "#1 of 63" | Opus 5: 67.21% | not stated | Vals harness; **internal inconsistency, see below** | Opus 5.5: Sep 2026; others earlier | [Vals home](https://www.vals.ai/home), [Vals Opus 5.5](https://www.vals.ai/models/anthropic_claude-opus-5-5) |
| LMArena Code Arena: WebDev | not found | not found | **1818** (Opus 5.5 Max, #1, CI overlaps #2) | Opus 5 Max: 1692 | Max | human-vote Elo | late Sep 2026 | [remio.ai](https://www.remio.ai/post/claude-opus-5-5-webdev-ranking-puts-anthropic-ahead-of-gpt-6-astra), [didcodexreset](https://didcodexreset.com/news/430a4a5c67fa4a8d9d2a16b3.html) |
| SWE-bench Pro | not found | 69.2% (aggregator, source unclear) | 89.9% (aggregator BenchLM) | n/a | unknown | **not confirmed as Scale SEAL standardized-scaffold results; probably vendor-reported** | Sep 2026 | [BenchLM](https://benchlm.ai/benchmarks/swe-bench-pro), [Morph](https://www.morphllm.com/claude-benchmarks) |

No single independent benchmark I found has confirmed scores for all three target models on the same version.

## Artificial Analysis Intelligence Index and components

### Takeaway
On AA's current Intelligence Index v4.3.2, Opus 5.5 (max, with fallback) scores 58, Opus 5 scores 51 and Opus 4.8 scores 42. I could not find a Sonnet 4.6 max-effort score on v4.3.2. Launch-time headline numbers (Opus 4.8 at 61.4, Sonnet 4.6 at 51, Sonnet 5 at 53) come from older index versions and must not be set beside the v4.3.2 figures.

### Cited Findings
- Index v4.3.2 is made up of 10 evals: AA-Briefcase v1.1, GDPval-AA v2.1, AutomationBench-AA, Terminal-Bench 4.0, SciCode, Humanity's Last Exam, GDP.pdf, CritPt, AA-Omniscience, AA-LCR v1.1 (snippet). — [AA comparison page](https://artificialanalysis.ai/models/comparisons/claude-opus-4-8-vs-claude-sonnet-4-6-non-reasoning-low-effort)
- AA announced Index v4.3, which upgrades Terminal-Bench to 4.0 and adds AutomationBench-AA, as part of a rollout toward v5 (snippet). — [AA X post](https://x.com/ArtificialAnlys/status/2097025638695940590); [AA changelog](https://artificialanalysis.ai/changelog)
- Opus 5.5 at max effort scores 58, "the highest score measured by several points". By effort: low 42, medium 51, high 54, xhigh 56, max 58. All AA model pages are titled "... with fallback" (snippet). — [AA Opus 5.5](https://artificialanalysis.ai/models/claude-opus-5-5), [AA Opus 5.5 article](https://artificialanalysis.ai/articles/claude-opus-5-5)
- Opus 5.5 leads on six of ten Index evals, including HLE 61.4% and SciCode 66.9%, plus GDPval-AA v2.1, AA-Briefcase v1.1, AA-Omniscience and AutomationBench-AA (no values for those four in the snippet). — [AA Opus 5.5 article](https://artificialanalysis.ai/articles/claude-opus-5-5)
- AA reports Opus 5.5 at the top of the Index with a 20% price cut ($4 / $20 per 1M tokens, against $5 / $25 for Opus 5), with parity against GPT-6 Astra on Terminal-Bench 4.0 and AutomationBench-AA (snippet). — [AA X post](https://x.com/ArtificialAnlys/status/2102438210798514391)
- Opus 4.8 (Adaptive Reasoning, max) scores 42 and Sonnet 4.6 (non-reasoning, low effort) scores "23 (estimated)" on the current comparison page (snippet). — [AA comparison](https://artificialanalysis.ai/models/comparisons/claude-opus-4-8-vs-claude-sonnet-4-6-non-reasoning-low-effort)
- Opus 5 (Adaptive Reasoning, max) scores 51, released 24 Jul 2026 (snippet). — [AA Opus 5](https://artificialanalysis.ai/models/claude-opus-5)
- At launch, Opus 4.8 scored 61.4 on the Index (+4.1 over Opus 4.7, +1.2 over GPT-5.5 xhigh) and 1890 on GDPval-AA at max effort (snippet). — [AA X post](https://x.com/ArtificialAnlys/status/2060117582120976868), [AA X post, GDPval](https://x.com/ArtificialAnlys/status/2060042848268083411)
- At launch, Sonnet 4.6 scored 51 on the Index (an 8-point gain over Sonnet 4.5) and used 74M output tokens to run it (snippet). — [AA Sonnet 4.6 article](https://artificialanalysis.ai/articles/sonnet-4-6-everything-you-need-to-know), [AA X post](https://x.com/ArtificialAnlys/status/2024259815930012105)
- Sonnet 5 scored 53 at max effort, "improves 6 points over Sonnet 4.6". It costs $2.29 per task on the Index, which AA puts at about 2x Sonnet 4.6 and about 15% more than Opus 4.8 (snippet). — [AA X post](https://x.com/ArtificialAnlys/status/2072062592923930666), [AA X post, cost](https://x.com/ArtificialAnlys/status/2072062595482456431)
- On Terminal-Bench 4.0, Opus 5.5 scores 59.6%, "level with the leader GPT-6 Astra (xhigh) and +11 points over Opus 5" (snippet). — [AA Opus 5.5 article](https://artificialanalysis.ai/articles/claude-opus-5-5)

### Inferences
- Opus 4.8 fell from 61.4 at launch to 42 on the current page. That gap is only explainable by an index re-version, so launch figures and current figures sit on different scales.
- Sonnet 5's 53 was published before the v4.3 announcement, judging by X status ID order. The implied Sonnet 4.6 figure of 47 (53 − 6) is therefore on an older version. It is inference only and should not be placed beside the v4.3.2 figures.
- On v4.3.2, as a like-for-like trio: Opus 5.5 58 > Opus 5 51 > Opus 4.8 42, all at max effort. Sonnet 4.6 max on v4.3.2 is missing.

### Gaps
- Sonnet 4.6 (max/adaptive) score on v4.3.2. The page exists ([AA Sonnet 4.6 max](https://artificialanalysis.ai/models/claude-sonnet-4-6-adaptive)) but its value was not in any snippet.
- Per-component v4.3.2 scores (Terminal-Bench 4.0, GDPval-AA, SciCode) for Opus 4.8 and Sonnet 4.6.
- Total cost to run the Index for Opus 5.5 and Opus 4.8. The only cost-per-task data point found is Sonnet 5 at $2.29.
- Exactly which index version Opus 4.8's 61.4 was measured on.

## Contradictions with Anthropic's launch claims

### Takeaway
Two independent harnesses score Opus 5.5 lower on Terminal-Bench 4.0 than Anthropic does: AA measured 59.6% and Vals 61.62%, against Anthropic's 66.4%. On AA's run the gap puts Opus 5.5 level with GPT-6 Astra rather than clearly ahead.

### Cited Findings
- Anthropic reports 66.4% on Terminal-Bench 4.0 (vs GPT-6 Astra 57.9%). AA's independent figure is 59.6%, in a configuration "that carries Anthropic's server-side safeguard routing inside it". The two numbers differ in harness, effort and routing (snippet). — [Van Data Team](https://vandatateam.com/blog/claude-opus-5-5-benchmarks), [Anthropic](https://www.anthropic.com/claude-opus-5-5) (cited only for the contradiction)
- Vals: Opus 5.5 scores 61.62% on Terminal-Bench 4.0 (#1) and 87.64% on Terminal-Bench 2.1 (snippet). — [Vals Opus 5.5](https://www.vals.ai/models/anthropic_claude-opus-5-5)

### Inferences
- AA runs Opus 5.5 "with fallback", which may lower scores relative to Anthropic's internal runs. That is plausibly part of the gap, but it has not been verified.

### Gaps
- The effort setting and harness Anthropic used for the 66.4% (not read on the page).

## Vals.ai

### Takeaway
Vals has Index scores for all three target models: Sonnet 4.6 60.07%, Opus 4.8 70.36%, Opus 5.5 69.69%. The numbers are internally inconsistent, so they must be flagged before anyone puts them side by side.

### Cited Findings
- Opus 5.5 ranks #1 of 63 on the Vals Index at 69.69% and $22.30 per test, ahead of Claude Fable 5.1 (68.83%), Opus 5 (67.21%) and GPT-6 Astra (66.61%). It is weak on Harvey Legal Agent (3.75%) (snippet). — [Vals Opus 5.5](https://www.vals.ai/models/anthropic_claude-opus-5-5)
- Opus 4.8 scores 70.36% on the Vals Index and Sonnet 4.6 scores 60.07%. Cost per test: Opus 4.8 $10.22, Sonnet 4.6 $3.04, Fable 5 $19.23 (snippet; date unknown). — [Vals home](https://www.vals.ai/home)
- Opus 5.5 took #1 on the Vals RSI Index (37.13%) (snippet). — [Vals X post](https://x.com/ValsAI/status/2102445423852158999)

### Inferences
- If Opus 5.5 at 69.69% is "#1 of 63", then Opus 4.8's 70.36% must come from an earlier Vals Index composition. The three numbers are **probably not on the same index version**, so do not rank them against each other without checking the page.

### Gaps
- Vals Index version and date for each model; effort settings.

## Public leaderboards (SWE-bench Pro, Terminal-Bench, LMArena, METR, others)

### Takeaway
No leaderboard I found gave confirmed same-version scores for all three models. The SWE-bench Pro figures come only from aggregators and are likely vendor-reported. LMArena WebDev covers Opus 5.5 and Opus 5 only. METR has a predeployment report on Opus 5.5 but no number surfaced.

### Cited Findings
- SWE-bench Pro: BenchLM lists Opus 5.5 at 89.9% (#1) as of 22 Sep 2026 (snippet). That date is the launch day, which strongly suggests a vendor-reported figure rather than Scale's SEAL run. — [BenchLM](https://benchlm.ai/benchmarks/swe-bench-pro); Scale's own page [labs.scale.com](https://labs.scale.com/leaderboard/swe_bench_pro) was not readable.
- Morph lists Opus 4.8 at 69.2% on SWE-bench Pro and 88.6% on Terminal-Bench 2.1, and Opus 5 at 89.1% on Terminal-Bench 2.1. It is an aggregator and the provenance is unclear (snippet). — [Morph](https://www.morphllm.com/claude-benchmarks)
- Official tbench.ai Terminal-Bench 2.1 runs: Claude Fable 5.1 57.9% ± 3.8, Opus 5 51.8% ± 3.4 (snippet via aggregator). This conflicts sharply with the 88–89% Terminal-Bench 2.1 figures above, a sign of different harnesses and agents. — [QCode.cc](https://qcode.cc/en/terminal-bench-2-1-leaderboard)
- Terminal-Bench 4.0 scores are not comparable with 2.1 scores, because 4.0 is harder (snippet). — [Vals TB 4.0](https://www.vals.ai/benchmarks/terminal-bench-4)
- LMArena Code Arena WebDev: Opus 5.5 (Max) 1818 (#1, +26 over GPT-6 Astra Max at 1792), Claude Fable 5.1 Max 1755, Opus 5 Max 1692. The confidence intervals of #1 and #2 overlap and Opus 5.5 has fewer votes (snippet). — [remio.ai](https://www.remio.ai/post/claude-opus-5-5-webdev-ranking-puts-anthropic-ahead-of-gpt-6-astra), [didcodexreset](https://didcodexreset.com/news/430a4a5c67fa4a8d9d2a16b3.html)
- METR published a predeployment evaluation of Opus 5.5 on 22 Sep 2026. The snippet says Opus 5.5 is "an on-trend improvement over Fable 5.1", with no time-horizon number (snippet; page blocked). — [METR](https://metr.org/blog/2026-09-22-claude-opus-5-5/)

### Inferences
- Terminal-Bench 2.1 figures for Claude models range from about 52% to about 89% depending on the source. Treat any Terminal-Bench 2.1 comparison as unreliable unless harness and agent are named.

### Gaps
- Not searched, or nothing found, within the time budget: SWE-bench Verified (official), Aider polyglot, LiveBench, Epoch AI Benchmarking Hub, OSWorld-Verified leaderboard, METR time horizon for Opus 4.8 / Sonnet 4.6.
- Sonnet 4.6 and Opus 4.8 on LMArena WebDev.
- Independent vendor tests (Snorkel, Endor Labs, Cursor, Kilo/Cline) comparing the three models were not found or searched.
- Scale SEAL SWE-bench Pro (standardized scaffold) scores for any of the three models.
