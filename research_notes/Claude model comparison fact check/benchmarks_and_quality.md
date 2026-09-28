# Fact check: benchmark and quality claims in "Claude Opus 5.5 vs Opus 4.8 vs Sonnet 4.6" (Sept 2026)

Method note: the Anthropic launch pages were downloaded raw and grepped (not only summarised by a model). The Opus 5.5 page carries per-effort data points for its cost-vs-score charts as `aria-label` attributes (e.g. "Opus 5.5 · med: 57.6% $2.94"). Those points are the source of all the per-effort figures below. The Opus 4.8, Sonnet 4.6 and Sonnet 5 benchmark tables are images with no machine-readable numbers. Blocked by the network egress proxy, so they could not be fetched: techcrunch.com (the article the PDF cites), artificialanalysis.ai, snorkel.ai, endorlabs.com, morphllm.com, marktechpost.com, every.to and labs.scale.com. Figures from those sites come from search-result snippets only and are marked as such.

## Q1. Which effort level each table figure used, and Opus 5.5's scores at default medium effort

### Takeaway
All four Opus 5.5 vs Opus 5 figures in the PDF match Anthropic's launch table exactly. However, three of the four Opus 5.5 figures are at **max** effort, not the medium default the PDF's cost model assumes. Terminal-Bench is at xhigh, and OSWorld's effort is not stated. The Opus 5 comparison figures are also at max. At medium effort Opus 5.5 scores noticeably lower: Terminal-Bench 57.6%, CursorBench 52.5%, GDPval-AA 1576 Elo. No OSWorld figure is published for medium.

### Cited Findings
- Table footnote, verbatim: "Unless otherwise noted, all Claude Opus 5.5 results use adaptive thinking at max effort. Terminal-Bench 4.0 results are reported for Claude Opus 5.5 at xhigh effort and GPT-6 Astra at high effort, as reported by OpenAI; these represent each model's highest score. Claude Opus 5.5 was evaluated with its production safeguards enabled. When they intervened, cybersecurity tasks were completed by Claude Opus 4.8, and biology and frontier LLM development tasks were completed by Claude Opus 5." — [Anthropic, Introducing Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
- Launch table rows (Opus 5.5 / Fable 5.1 / Opus 5 / GPT-6 Astra / GPT-5.6 Sol) — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)
  - Terminal-Bench 4.0: 66.4% / 55.8% / 52.3% / 57.9% / 37.3%. Standard error ±2.6 pts for Opus 5.5 and ±1.6–2 pts for the other Claude models. The public leaderboard lists Opus 5 at 51.8% (5 trials/task, Claude Code harness); Anthropic's own setup gave 52.3%.
  - FrontierCode v1.1 (Main): 54.4% / 50.3% / 48.0% / 53.3% / 47.5%
  - CursorBench 4.0: 57.8% / 51.8% / 46.6% / — / 41.7%
  - GDPval-AA v2.1: 1846 / 1735 / 1708 / 1542 / 1588 Elo
  - AutomationBench (run by Zapier, no fallback): 40.0% / 31.4% / 26.9% / 41.4% / 28.8%
  - Humanity's Last Exam (with tools): 67.7% / 65.6% / 63.6% / 57.2% / —
  - Terminal-Bench-Science 0.1: 58.7% / 52.6% / 29.0% / 64.6% / 22.4%
  - OSWorld 2.0 ("partial" credit): 81.8% / 80.7% / 74.0% / — / —
  - Chartography (with tools): 89.0% / 88.4% / 83.4%
- Per-effort chart data for Opus 5.5 (score, cost per task or attempt), from the launch-page charts — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)
  - Terminal-Bench 4.0: low 38.5% ($1.29); **med 57.6% ($2.94)**; high 64.2% ($3.88); xhigh 66.4% ($7.35); max 64.8% ($11.24). Max scores below xhigh, which is why the table uses xhigh ("highest score").
  - CursorBench 4.0: low 43.7%; **med 52.5% ($2.90)**; high 56.0%; xhigh 56.0%; max 57.8% ($13.43). The prose confirms: "At default effort (medium), Opus 5.5 scores 52.5%, compared to 51.8% for Fable 5.1 (max) and 46.6% for Opus 5 (max)."
  - GDPval-AA v2.1: low 1224; **med 1576 ($0.86)**; high 1692; xhigh 1820; max 1846 ($8.92). The prose confirms 1846 is "at max effort".
  - FrontierCode v1.1: low 47.3%; **med 54.6% ($0.80)**; high 54.0%; xhigh 51.4%; max 54.4% ($6.19). The table shows the max figure (54.4%). The prose cites the medium figure (54.6%).
  - AutomationBench: low 23.3%; med 28.6%; high 32.0%; xhigh 34.4%; max 40.0%.
  - WANDR: low 31.2%; med 62.8%; high 67.3%; xhigh 71.3%; max 72.3%. Anthropic ran this in an offline setup that is "not directly comparable" to Perplexity's published one.
  - OSWorld 2.0: no per-effort chart and no effort level stated. Under the footnote's default it would be max effort. No medium figure is published.
- The Opus 5 comparison figures in the PDF table are Opus 5 at **max**. Chart data for Opus 5: Terminal-Bench max 52.3% (high 47.0%, med 41.2%); CursorBench max 46.6% (high 44.7%); GDPval-AA max 1708 (high 1581, med 1476) — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)

### Inferences
- The PDF's table is numerically accurate. Its "(xhigh)" label on Terminal-Bench is correct. The other three rows omit that they are max-effort results. That matters because the PDF's cost model and its "defaults to medium" framing both assume medium effort.
- A like-for-like table at the PDF's assumed medium effort would read: Terminal-Bench 57.6%, CursorBench 52.5%, GDPval-AA 1576, OSWorld unknown.

### Gaps
- OSWorld 2.0's effort level is not stated explicitly beyond the blanket "max unless noted" footnote, and no per-effort OSWorld data was found.
- The Opus 5.5 system card was not fetched. It may contain more per-effort data.

## Q2. "Opus 5.5 defaults to medium, which already outperforms Opus 5 at high"

### Takeaway
Mostly true for coding, but not universally. On GDPval-AA (knowledge work), Opus 5.5 at medium (1576) is marginally *below* Opus 5 at high (1581), and far below Opus 5 at max (1708). On WANDR, Opus 5.5 at medium (62.8%) is below Opus 5 at high (64.6%). The PDF's section 3 says medium "beats Opus 5 at high on coding **and knowledge work**", and Anthropic's own chart data contradicts the knowledge-work half.

### Cited Findings
- Opus 5.5 medium vs Opus 5 high, from the chart data — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)
  - Terminal-Bench 4.0: 57.6% vs 47.0%, a win. It also beats Opus 5 at max (52.3%). Anthropic: "Opus 5.5 at default effort beats Opus 5 at max effort for about a fifth of the cost."
  - CursorBench 4.0: 52.5% vs 44.7%, a win.
  - FrontierCode: 54.6% vs 48.0%, a win. Opus 5's medium score is 53.4%.
  - AutomationBench: 28.6% vs 20.6%, a win. Anthropic: "Opus 5.5 outscores Opus 5 and GPT-5.6 Sol at every effort level."
  - GDPval-AA v2.1: **1576 vs 1581, a narrow loss**. The launch text only says medium beats *GPT-6 Astra at max* (1542), not Opus 5 at high.
  - WANDR: **62.8% vs 64.6%, a loss**.
- Customer quotes support the claim in specific settings. One partner said medium "matched Opus 5 on high effort, while using 20 to 25% fewer output tokens". Another said that at its lowest effort Opus 5.5 "beat Opus 5 at high effort on our BigFinance Bench with about 60% fewer output tokens". These are testimonials, not controlled evaluations. — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)

### Inferences
- The accurate statement is: "Opus 5.5 at medium beats Opus 5 at high (and often at max) on Anthropic's agentic coding benchmarks. On GDPval-AA knowledge work it roughly ties Opus 5 at high and is well below Opus 5 at max."

### Gaps
- No per-effort data for OSWorld or Humanity's Last Exam.

## Q3. "Opus 5.5 beats Opus 5 and even Fable 5.1 on Anthropic's launch benchmarks" / "clearly beats Opus 5 and Fable 5.1"

### Takeaway
Opus 5.5 beats Opus 5 clearly on every row. Its lead over Fable 5.1 holds on all 9 launch rows at the model's best effort, but "clearly" overstates it. Several Fable margins are within about 1–2 points and inside the stated standard error. Anthropic itself says the real-world gap to Fable 5.1 is "narrower than these scores suggest" and pitches Opus 5.5 as performing "at the level of" Fable 5.1, not above it. At medium effort Opus 5.5 trails Fable 5.1 (max) on GDPval-AA and WANDR. One independent security benchmark also places Fable 5.1 ahead.

### Cited Findings
- Anthropic's framing: "It performs at the level of Claude Fable 5.1 on most work and costs 40% less to run than Opus 5." Also: "at these levels of capability we've found that benchmark margins have become a less reliable guide to real-world differences. In our own use, the gap between Opus 5.5 and Claude Fable 5.1 is narrower than these scores suggest." — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)
- Margins of Opus 5.5 over Fable 5.1 in the table: OSWorld 2.0 +1.1 (81.8 vs 80.7); Chartography +0.6; Humanity's Last Exam +2.1; FrontierCode +4.1; CursorBench +6.0; Terminal-Bench +10.6; GDPval-AA +111 Elo; AutomationBench +8.6; TB-Science +6.1. Opus 5.5 does *not* beat GPT-6 Astra on AutomationBench (40.0 vs 41.4) or Terminal-Bench-Science (58.7 vs 64.6). — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)
- At medium effort vs Fable 5.1 at max: Terminal-Bench 57.6 vs 55.8, a win; CursorBench 52.5 vs 51.8, a win within noise; FrontierCode 54.6 vs 50.3, a win; GDPval-AA 1576 vs 1735, **a loss**; WANDR 62.8 vs 68.7, **a loss**. — [Anthropic chart data](https://www.anthropic.com/news/claude-opus-5-5)
- Secondary summary (search snippet): Opus 5.5 "scores above Fable 5.1 on all 9 headline benchmarks … However, three of those margins are 2.1 points or less." — [search result aggregating myclaw.ai / emergent.sh comparisons](https://myclaw.ai/blog/opus-5-5-vs-fable-5-1)
- Endor Labs secure-coding benchmark (from search snippet; page blocked): Opus 5.5 in Claude Code scored 68.7% FuncPass and 33.5% SecPass, **behind Fable 5.1** (87.2% and 37.4%). It was also the fastest and cheapest Anthropic run (median 2.2 minutes, $116 total). With memorized solves counted it would score 94.4% and 52.5%. Endor calls it "a strong Opus 5 rather than a new leader" on secure coding, with "the largest [memorization tax] recorded". — [Endor Labs](https://www.endorlabs.com/learn/opus-5-5-6x-cheaper-and-2x-faster-than-fable-5-1-but-memorization-keeps-it-off-the-top-spot)
- Anthropic internal HAProxy C-to-Rust test: both models passed nearly all regression tests. Opus 5.5 took 9.5 hours vs 12, and cost 51% less. This is a parity-at-lower-cost result, not a quality win. — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)
- The Fable 5.1 announcement itself was not fetched. The Fable figures here come from the Opus 5.5 launch table.

### Inferences
- "Beats Fable 5.1 on Anthropic's launch benchmarks" is literally correct for the best-effort table. "Clearly beats" is misleading. A fairer summary is "matches or modestly beats Fable 5.1 at much lower cost", which is Anthropic's own positioning.

### Gaps
- The TechCrunch article could not be accessed (egress blocked). Its headline says "Fable-level performance", which is consistent with parity rather than clear superiority.

## Q4. "Anthropic publishes no direct Opus 5.5 vs Opus 4.8 numbers"

### Takeaway
Correct. Opus 4.8 appears on the Opus 5.5 launch page only as the fallback model for cybersecurity tasks. It has no benchmark row or chart point.

### Cited Findings
- The launch table and charts compare only Opus 5.5, Fable 5.1, Opus 5, GPT-6 Astra and GPT-5.6 Sol. Opus 4.8 is mentioned only in this context: "cybersecurity tasks were completed by Claude Opus 4.8" and "most cybersecurity tasks will be re-routed to Opus 4.8." — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)
- Caveat for the report: Opus 5.5's scores on cyber-related benchmark tasks partly reflect Opus 4.8 output because of that fallback. Anthropic says the fallback "likely reduces Claude Opus 5.5's performance on these benchmarks". — [Anthropic](https://www.anthropic.com/news/claude-opus-5-5)

### Inferences
- The Opus 5.5 > Opus 4.8 ranking has to be inferred through Opus 5. The inference is strong, but the size of the gap is not quantified by Anthropic.

### Gaps
- The Opus 5.5 system card may contain Opus 4.8 comparisons. It was not checked.

## Q5. "Opus 5 was described as a step-change over Opus 4.8 (more than double its score on one coding benchmark, at lower cost per task)"

### Takeaway
Correct. The benchmark is **Frontier-Bench v0.1**. Anthropic says Opus 5 "more than doubles Opus 4.8's performance at a lower cost per task". Exact scores are not given in the text; they appear only in a chart image. Note that Frontier-Bench v0.1 is not the same benchmark as the "FrontierCode v1.1" used on the Opus 5.5 page.

### Cited Findings
- Verbatim: "on Frontier-Bench v0.1, Opus 5 surpasses all other models, and more than doubles Opus 4.8's performance at a lower cost per task." Footnote: "internal run of Frontier-Bench v0.1, on the mini-SWE-agent harness and a GKE backend, mean reward over 5 attempts per task. Opus 4.8 served as fallback on safety-classifier refusals for Opus 5 and Fable 5." Opus 5 was released on Jul 24, 2026. — [Anthropic, Introducing Claude Opus 5](https://www.anthropic.com/news/claude-opus-5)
- Other Opus 5 vs 4.8 statements: "greatly improved performance for the same cost as its predecessor, Opus 4.8" (both at $5/$25). Opus 5 is +10.2 pts on an internal organic-chemistry benchmark and +7.7 pts on protein-variant prediction, and "better performance than Opus 4.8 on every one of our life sciences evaluations". — [Anthropic](https://www.anthropic.com/news/claude-opus-5)
- The Opus 5 page does not use the phrase "step-change". Customer quotes call it "a clear generational step up from Opus 4.8" and "a strict upgrade over Opus 4.8". — [Anthropic](https://www.anthropic.com/news/claude-opus-5)

### Inferences
- The PDF's paraphrase is fair. "Step-change" is the PDF's own word, but it is well supported by Anthropic's "greatly improved" and the customer quotes.

### Gaps
- The Frontier-Bench v0.1 absolute scores for Opus 5 and Opus 4.8 are only in a chart image and could not be extracted.

## Q6. SWE-bench Pro figures (Opus 4.8 69.2%, Sonnet 4.6 58.1%) and "Sonnet 4.6 sits well below Opus 4.8"

### Takeaway
The figures match what multiple secondary sources attribute to Anthropic's own tables: Opus 4.8 69.2% (up from Opus 4.7's 64.3%) and Sonnet 4.6 58.1%. Primary verification failed because Anthropic's tables are images and Scale's leaderboard is blocked. The effort level and harness are not stated anywhere I could access, so these look like Anthropic self-reported figures, not Scale leaderboard figures. The claim that "Sonnet 4.6 sits well below Opus 4.8" is supported by Anthropic's own wording.

### Cited Findings
- Search snippets (pages not fetchable): "On SWE-bench Pro … Opus 4.8 scores 69.2%, up from 64.3% for Opus 4.7"; "Sonnet 5's 63.2% is a five-point gain over Sonnet 4.6's 58.1%, bringing it within striking distance of Opus 4.8's 69.2%." — [DataCamp / Vellum / LLMReference via search](https://www.datacamp.com/blog/claude-opus-4-8); [codersera / MarkTechPost via search](https://www.marktechpost.com/2026/07/13/anthropic-claude-sonnet-5-vs-sonnet-4-6-vs-opus-4-8-agentic-coding-benchmarks-api-pricing-and-cost-performance-tradeoffs-compared/)
- Anthropic's Opus 4.8 launch post (May 28, 2026) presents its benchmark table as an image. The text footnotes mention Terminal-Bench 2.1 (Terminus-2 harness) and OSWorld-Verified changes, but give no SWE-bench Pro text or effort level. Opus 4.8's default effort is high. — [Anthropic, Introducing Claude Opus 4.8](https://www.anthropic.com/news/claude-opus-4-8)
- The Sonnet 4.6 launch post (Feb 17, 2026) contains no SWE-bench Pro figure in its text. It reports SWE-bench Verified (80.2% with a prompt modification) and an ARC-AGI-2 figure at max effort (60.4% at high). — [Anthropic, Introducing Claude Sonnet 4.6](https://www.anthropic.com/news/claude-sonnet-4-6)
- Anthropic's Sonnet 5 launch post (Jun 30, 2026), verbatim: "The previous best Sonnet model (Sonnet 4.6) fell well short of Opus 4.8." It also says "Sonnet 5 narrows the gap: its performance is close to that of Opus 4.8". — [Anthropic, Introducing Claude Sonnet 5](https://www.anthropic.com/news/claude-sonnet-5)
- Secondary: Opus 4.8 leads Sonnet 4.6 on SWE-bench Verified 88.6% vs 79.6%, GPQA Diamond 93.6% vs 89.9%, and LiveCodeBench 88.8% vs 80%. — [LLMReference via search](https://www.llmreference.com/compare/claude-opus-4-8/claude-sonnet-4-6)

### Inferences
- The SWE-bench Pro numbers are almost certainly Anthropic-reported, probably from the Sonnet 5 launch table, which compares Sonnet 4.6 and Opus 4.8. The PDF should label them as vendor-reported with unstated effort.
- An 11.1-point SWE-bench Pro gap plus Anthropic's "fell well short" wording supports "well below".
- Presentation issue: the PDF table puts SWE-bench Pro in the same grid as Opus 5.5 and Opus 5 with dashes. That implies comparability, but SWE-bench Pro is a different benchmark with no Opus 5 or 5.5 figure, so no chain can be computed from it.

### Gaps
- No primary-source text for 69.2% or 58.1%, and no effort level for either. The Scale SWE-bench Pro leaderboard (labs.scale.com) was blocked.

## Q7. Independent (non-Anthropic) evaluations of relative quality

### Takeaway
Independent evidence broadly confirms Opus 5.5 > Opus 5 and places Opus 5.5 near Fable 5.1: ahead at max effort, tied at default settings. Artificial Analysis ranks Opus 5.5 (max) first on its Intelligence Index. At medium effort Opus 5.5 scores 51, the same as Fable 5.1 at its default. Endor Labs finds Fable 5.1 ahead on secure coding. No usable independent Opus 5.5 vs Opus 4.8 or Sonnet 4.6 comparison on a common index version was found.

### Cited Findings
- Artificial Analysis (search snippets; site blocked): Opus 5.5 at max scores 58 on the AA Intelligence Index, "the highest score Artificial Analysis has measured by several points". xhigh scores 56, high 54, medium 51. It "brings Anthropic to parity with GPT-6 Astra on evaluations like Terminal-Bench 4.0 and AutomationBench-AA, while extending Anthropic's lead in agentic knowledge work". Opus 5.5 (max) leads AA-Briefcase v1.1 at 1,822 Elo (+143 over Fable 5.1) and GDPval-AA v2.1 at 1,846. — [Artificial Analysis article](https://artificialanalysis.ai/articles/claude-opus-5-5); [AA on X](https://x.com/ArtificialAnlys/status/2102438210798514391)
- Via secondary snippet: AA independently measures Opus 5.5 at 59.6% on Terminal-Bench 4.0 (Anthropic reports 66.4% at xhigh), with Fable 5.1 at about 52%. At default API settings the two models tie at 51 on the AA index, and Opus 5.5 costs about a third as much per task ($1.34 vs $3.91). — [search result citing AA, via myclaw.ai / emergent.sh](https://emergent.sh/learn/claude-fable-5-1-vs-opus-5-5). Unverified against AA directly.
- AA snippets for older models: Opus 4.8 (Adaptive Reasoning, Max) scores 42, and Sonnet 4.6 (adaptive, max) scores 51. These come from different pages and probably different index versions (the Sonnet 4.6 article dates from February 2026), so **they are not comparable**. Do not use them to rank Sonnet 4.6 above Opus 4.8. — [AA comparison](https://artificialanalysis.ai/models/comparisons/claude-opus-4-8-vs-claude-sonnet-4-6-non-reasoning-low-effort); [AA Sonnet 4.6](https://artificialanalysis.ai/articles/sonnet-4-6-everything-you-need-to-know)
- Endor Labs secure-coding results: Fable 5.1 is ahead of Opus 5.5 (see Q3). — [Endor Labs](https://www.endorlabs.com/learn/opus-5-5-6x-cheaper-and-2x-faster-than-fable-5-1-but-memorization-keeps-it-off-the-top-spot)
- Snorkel AI (search snippet only): on its frontier coding task set, Opus 5.5 has a 68% pass rate vs 61% for Opus 5 and 49% for Fable 5.1. — [Snorkel AI](https://snorkel.ai/blog/opus-5-5-vs-opus-5-vs-fable-5-1-coding-benchmark-results/)
- A GitHub issue on anthropics/claude-code (#83510) alleges quality regressions in generation 5 models (Fable 5, Opus 5, Sonnet 5) and under-disclosed fallback to Opus 4.8. This is a user report, not an evaluation. — [GitHub issue](https://github.com/anthropics/claude-code/issues/83510)
- LMArena: no Opus 5.5 results were found in searches.

### Inferences
- Independent data supports Opus 5.5 ≥ Fable 5.1 > Opus 5 on general intelligence and agentic work at max effort. At default or medium effort, Opus 5.5 is roughly *equal* to Fable 5.1. On secure coding, one independent evaluator puts Fable 5.1 ahead. That makes "clearly beats Fable 5.1" too strong.
- AA's independent Terminal-Bench 4.0 result (59.6%) sits between Anthropic's medium (57.6%) and xhigh (66.4%) figures. The effort level behind AA's number was not confirmed.

### Gaps
- All AA, Snorkel, Endor and Every figures come from search snippets because the sites were blocked. The report writer should treat them as lower-confidence.
- No LMArena data was found. No independent Opus 5.5 vs Opus 4.8 or Sonnet 4.6 comparison on a common methodology was found.

## Summary verdicts

| PDF claim | Verdict | Key reason |
|---|---|---|
| Opus 5.5 >> Opus 4.8 > Sonnet 4.6 | Directionally correct, but ">>" is unquantified | Supported only by a chain through Opus 5; no direct numbers exist |
| Table figures 66.4/52.3, 57.8/46.6, 1846/1708, 81.8/74.0 | Correct numbers, **misleading presentation** | Opus 5.5 figures are max effort (Terminal-Bench is xhigh; OSWorld effort unstated), and Opus 5 figures are also max. At medium, Opus 5.5 scores 57.6% / 52.5% / 1576 / not published |
| SWE-bench Pro 69.2% / 58.1% | Likely correct (vendor-reported), primary text unverifiable | Effort and harness not stated; different benchmark from the other rows |
| No direct Opus 5.5 vs 4.8 numbers | Correct | Opus 4.8 appears only as the cyber fallback |
| Opus 5 more than doubled 4.8 on one coding benchmark at lower cost | Correct | The benchmark is Frontier-Bench v0.1 (internal run, mini-SWE-agent harness) |
| Opus 5.5 "clearly" beats Opus 5 and Fable 5.1 | True for Opus 5; **overstated for Fable 5.1** | Several margins are about 1–2 pts. Anthropic says the gap is "narrower than these scores suggest" and pitches "at the level of" Fable. Fable 5.1 leads at medium effort on GDPval-AA and WANDR, and leads Endor's secure-coding benchmark |
| Medium already outperforms Opus 5 at high (coding and knowledge work) | **Partly incorrect** | True on coding benchmarks. On GDPval-AA medium is 1576 vs Opus 5 high 1581, and on WANDR 62.8% vs 64.6% |
| Sonnet 4.6 well below Opus 4.8 | Correct | Anthropic: Sonnet 4.6 "fell well short of Opus 4.8" |
