# Effort levels and token-efficiency claims: fact check of "Claude Opus 5.5 vs Opus 4.8 vs Sonnet 4.6" (Sept 2026 PDF)

This check was done on 2026-09-28. All Anthropic docs pages were fetched as raw markdown (`<url>.md`), and the anthropic.com news pages were fetched as HTML and converted to text. Every page I tried was accessible except `.../about-claude/models/whats-new-claude-5-5` (404). The "What's new" page actually lives at `/docs/en/models/opus-5-5/whats-new-opus-5-5`.

Verdict summary:

| # | PDF claim | Verdict |
|---|---|---|
| 1 | Effort level table (levels, defaults, whether thinking can be turned off) | **Correct** |
| 2 | "medium ... already outperforms Opus 5 at high"; "low comes close on several coding tests" | **Mostly correct, but a little overstated.** Anthropic says "matches or exceeds", not "outperforms" or "beats" |
| 3 | "At the same level name it thinks more than Opus 5, so reserve xhigh/max for work with a measured gain" | **Correct** |
| 4 | "stepping down one level roughly halves output spend" | **Incorrect / unsupported.** Anthropic measured medium at about 70% of high's cost, not 50% |
| 5 | "high to medium about 2 points for half the cost; high to low about 8 points for a quarter"; "research ... medium matched the default at 70-85% of the cost" | **Partly incorrect.** The quality points are about right, but both cost fractions are wrong. The research figure is 70-87% and was measured on Fable 5, not on an Opus model |
| 6 | "run everything at low and re-run failures ... same pass rate for about half the cost" | **Roughly correct.** The source says "a little over half the cost" with a slightly *higher* pass rate |
| 7 | Token efficiency: "half the tokens of Opus 5 at high on coding", "40% fewer output tokens on analysis", "Anthropic summarises this as about 40% lower running cost" | **Misattributed / conflated.** The half-token and 40% figures come mostly from customer quotes. Anthropic's 40% cost figure *includes* the 20% per-token price cut |
| 8 | Caveat: "assumes 5.5 uses as many tokens as 4.8 at the same level ... real savings probably larger" | **Not sound as stated.** Anthropic's docs say 5.5 thinks *more* per level than Opus 5, so the direction of the error is uncertain and could go against 5.5 |

## 1. Effort levels, defaults and whether thinking can be turned off

### Takeaway
The PDF's effort table is correct on all three rows: which levels each model supports, each model's default, and whether thinking can be turned off. One nuance: on Opus 4.8 and Sonnet 4.6, thinking is off *by default*, so "Thinking off? Yes" is true, and it is also the default state.

### Cited Findings
- **Which models support xhigh.** From the effort-levels table: `xhigh` is "Available on Claude Fable 5.1, Claude Mythos 5.1, Claude Fable 5, Claude Mythos 5, Claude Opus 5.5, Claude Opus 5, Claude Opus 4.8, Claude Opus 4.7, and Claude Sonnet 5". Sonnet 4.6 is not on that list. The `max` list includes Opus 5.5, Opus 4.8 and Sonnet 4.6. The page adds: "Not every model that supports `max` supports `xhigh`." — [Effort](https://platform.claude.com/docs/en/build-with-claude/effort)
- **Default levels.** "Most Claude models default to high effort ... Claude Opus 5.5 defaults to medium." Also: "Setting `effort` to the model's default (`"medium"` on Claude Opus 5.5, `"high"` on other models)". — [Effort](https://platform.claude.com/docs/en/build-with-claude/effort)
- **Opus 4.8 default.** "The API default is `high`." Anthropic's recommended *starting point* for Opus 4.8 is different, though: "Start with `xhigh` for coding and agentic use cases". — [Effort](https://platform.claude.com/docs/en/build-with-claude/effort)
- **Sonnet 4.6 default.** "Sonnet 4.6 defaults to `high` effort." Anthropic also calls Medium the "(recommended default)" for Sonnet 4.6. — [Effort](https://platform.claude.com/docs/en/build-with-claude/effort)
- **Opus 5.5 levels and thinking.** "Claude Opus 5.5 supports all five effort levels, and `medium` is the default ... Adaptive thinking is always on and can't be turned off, so effort is the primary control ... Requests that set `thinking: {"type": "disabled"}` return a 400 error at every effort level." — [Effort](https://platform.claude.com/docs/en/build-with-claude/effort)
- **Effort is the only control on Opus 5.5.** Effort is "the only request parameter that controls it" (thinking depth) on Opus 5.5. — [Opus 5.5 migration guide](https://platform.claude.com/docs/en/models/opus-5-5/migration-guide)
- **Per-model thinking table.** Opus 5.5 is "Adaptive only | Always on | rejects `"enabled"`, `"disabled"`". Opus 4.8 is "Adaptive only | Off | rejects `"enabled"`". Sonnet 4.6 is "Adaptive, extended (deprecated) | Off | None". — [Thinking troubleshooting](https://platform.claude.com/docs/en/build-with-claude/thinking-troubleshooting)
- **Thinking off without a thinking field.** "On Claude Opus 4.8 and earlier Opus models, requests without a `thinking` field run without thinking." — [Opus 5.5 migration guide](https://platform.claude.com/docs/en/models/opus-5-5/migration-guide)

### Inferences
- The PDF could add that Opus 4.8 and Sonnet 4.6 run *without* thinking unless you turn it on. So "Opus 5.5 at medium vs Opus 4.8 at medium" is not a like-for-like thinking setup unless Opus 4.8 is also set to adaptive thinking.

### Gaps
- None material.

## 2. "Medium already outperforms Opus 5 at high"; "low comes close on several coding tests"

### Takeaway
This is supported by Anthropic's prompting guide, with one wording difference. Anthropic says medium "matches or exceeds" Opus 5 at high, while the PDF says "outperforms" and "beats". The "low comes close" part is accurate. Note that this is a comparison with **Opus 5**, not with Opus 4.8.

### Cited Findings
- "in Anthropic's testing, Claude Opus 5.5 at `medium` matches or exceeds Claude Opus 5 at `high` on coding and knowledge-work evaluations, and on several coding evaluations `low` comes close to it at much lower cost." — [Prompting Claude Opus 5.5](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-opus-5-5)
- "In Anthropic's testing, at its default `medium` effort the model matched or beat Claude Opus 5 at `high` effort on such tasks [agentic coding in a real repository], in fewer steps and with fewer tokens." — [Prompting Claude Opus 5.5](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-opus-5-5)
- There are also launch-post examples of default (medium) Opus 5.5 beating Opus 5 at *max* on specific benchmarks:
  - "Terminal-Bench 4.0 ... Opus 5.5 at default effort beats Opus 5 at max effort for about a fifth of the cost."
  - "CursorBench ... At default effort (medium), Opus 5.5 scores 52.5% ... 46.6% for Opus 5 (max)."
  - Source: [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)

### Inferences
- "Outperforms" is a slight overstatement of "matches or exceeds". "Matches or beats" would be the accurate wording.

### Gaps
- Anthropic does not publish a per-benchmark table of Opus 5.5 at medium versus Opus 5 at high in the docs.

## 3. "At the same level name it thinks more than Opus 5, so reserve xhigh/max for work with a measured gain"

### Takeaway
Correct. This closely paraphrases the Opus 5.5 prompting guide and the "What's new" page.

### Cited Findings
- "At a given level, Claude Opus 5.5 tends to think more per turn than Claude Opus 5, especially at `xhigh` and `max`. If you keep the `effort` value you set for Claude Opus 5, expect longer turns and more output tokens." Among the recommended adjustments: "Reserve `xhigh` and `max` for work where you've measured a quality gain." — [Prompting Claude Opus 5.5](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-opus-5-5)
- "**More thinking per turn at a given effort level.** At the same effort setting the model tends to think more per turn than Claude Opus 5, most of all at `xhigh` and `max`." — [What's new in Claude Opus 5.5](https://platform.claude.com/docs/en/models/opus-5-5/whats-new-opus-5-5)
- "Effort level names don't correspond to the same amount of thinking across models" — [Prompting Claude Opus 5.5](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-opus-5-5)

### Inferences
- None beyond the source.

### Gaps
- None.

## 4. "Effort is the main cost lever: stepping down one level roughly halves output spend"

### Takeaway
The first half is supported: Anthropic calls effort "the main control" and the "most direct way" to tune cost. The halving is **not supported**. Anthropic's measured cost for one step down (high to medium) is about 70% of high on long coding, and 70-87% (13-31% savings) on knowledge work. It takes two steps (high to low) to reach roughly a third to a half of the cost. Anthropic also measures total cost per task, not "output spend" specifically.

### Cited Findings
- **Effort as the main lever.**
  - "Effort is the most direct way to tune a model to your task." — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
  - "[Effort] is the main control for how much Claude Opus 5.5 thinks ... the first setting to adjust when trading off intelligence, latency, and cost." — [Prompting Claude Opus 5.5](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-opus-5-5)
- **Summary table, "Lower effort" row.** "Knowledge work: `medium` 13% to 31%, `low` a third to a half; long coding: `medium` about 30% and `low` about two thirds, both against `high`". The quality cost is "1 to 3 points on knowledge work, 2 to 8 on long coding". — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
- **xhigh vs high.** `xhigh` scored "about 1.4 points higher for 2.5 times the cost of `high`" (Opus 5.5, SWE-bench Pro subset). — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
- **Effort is a signal, not a budget.** "Effort is a behavioral signal, not a strict token budget." — [Effort](https://platform.claude.com/docs/en/build-with-claude/effort)

### Inferences
- Of the measured steps, only xhigh to high is close to a halving or more: cost falls to 1/2.5, or 40% of xhigh. Stepping down from high saves about 30% on coding and 13-31% on knowledge work. "Roughly halves" overstates the typical saving from one step.
- The claim should read something like: "Stepping down from high to medium cut cost about 30% on long coding in Anthropic's tests; from xhigh to high it cut cost about 60%."

### Gaps
- Anthropic publishes no output-token-only breakdown per effort step. Its figures are cost per task.

## 5. "General rule (Anthropic, long coding tasks)" and the research/knowledge-work figure

### Takeaway
**Partly incorrect.** The quality-point figures match Anthropic's (about 2.5 and about 8 points). The cost fractions are wrong: Anthropic measured medium at about 70% of high's cost, not half, and low at about one third, not one quarter. The research and knowledge-work range is 70-87%, not 70-85%, and it was measured on **Claude Fable 5**, not Opus 5.5.

### Cited Findings
- **Long coding (Opus 5.5).** "On SWE-bench Pro, measured against `high`, Claude Opus 5.5 scored about 2.5 points lower at its default, `medium`, for about 70% of the cost, and about 8 points lower at `low` for about a third of the cost". This is **Claude Opus 5.5**, on a 482-problem SWE-bench Pro subset that is "not comparable to the public leaderboard". — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
- **Knowledge work (Fable 5).** "On the research and knowledge-work benchmarks (WideSearch, DeepWideSearch, BrowseComp, and GDPval, all with Claude Fable 5), the curve of accuracy against cost is nearly flat: `low` gave up 1 to 3 points for a third to a half off the cost per task, `medium` matched the default's accuracy at about 70% to 87% of its cost". — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
- **Summary table.** Long coding: "`medium` about 30% and `low` about two thirds [saving], both against `high`". — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)

### Inferences
- A corrected version would read: "high to medium: about 2.5 points for about 70% of the cost; high to low: about 8 points for about a third of the cost (Opus 5.5, SWE-bench Pro subset). Research and knowledge work (measured on Fable 5): medium matched the default at 70-87% of the cost."
- The PDF's "half the cost" and "a quarter of the cost" figures do not match any Anthropic figure I found.

### Gaps
- Anthropic's docs publish no Opus 4.8 or Sonnet 4.6 effort sweep, so the PDF cannot apply this rule to those models from Anthropic data.

## 6. "Cheap trick: run at low, re-run failures ... the same pass rate for about half the cost"

### Takeaway
**Roughly correct.** Anthropic measured a slightly *higher* pass rate at "a little over half the cost", about 59%, which is roughly a 40% saving. "About half" is a slight overstatement of the saving. The measurement covers Opus 5.5 on the SWE-bench Pro subset only.

### Cited Findings
- "With Claude Opus 5.5 at `low`, 13% of tasks failed; with those re-run at `high`, about 97% passed for about $0.17 each, against 95.3% for $0.29 running everything at `high`: a slightly higher pass rate for a little over half the cost, counting the failed cheap attempts. Starting at `medium` instead solved about 97% for about $0.24." — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
- **Summary table, "Re-run failures" row.** "About 40% against running everything at `high`, at the same pass rate or slightly better". Quick-reference row: "on the coding benchmark measured, the pass rate held at about half the cost". — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
- **Conditions.**
  - "you need a failure signal (here, the benchmark's own tests)"
  - "every first-pass failure takes two runs' worth of wall-clock time"
  - The lift comes mostly from the second attempt: "use this policy for the saving, not the lift".
  - Source: [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)

### Inferences
- The figures work out to $0.17 / $0.29 ≈ 0.59 of the cost. The PDF should also mention the need for a pass/fail checker and the extra latency on failures.

### Gaps
- None.

## 7. Token efficiency: "half the tokens of Opus 5 at high on coding", "40% fewer output tokens on analysis", "40% lower running cost"

### Takeaway
**Misattributed and conflated.**
- Anthropic's docs say only, qualitatively, that at medium Opus 5.5 "matched or beat Opus 5 at high ... in fewer steps and with fewer tokens". The specific "about half the tokens" and "40% fewer" figures appear in **customer quotes**, with differing effort settings and metrics, not in Anthropic's own measurements. I found no source that states "about 40% fewer output tokens on analysis work" in those words.
- Anthropic's "40% less to run" **explicitly includes the per-token price cut**. Prices fell 20% on input and output and 60% on cache reads, so tokens per task fell by less than 40%.

### Cited Findings
- **Anthropic's own wording.**
  - "It performs at the level of Claude Fable 5.1 on most work and costs 40% less to run than Opus 5."
  - "Opus 5.5 requires less compute to serve than Opus 5, and its pricing reflects that. Our tests show that at default settings it will cost 40% less than Opus 5 on typical workloads. Input and output tokens are $4 and $20 per million, 20% less than Opus 5. Cache reads ... $0.20 per million tokens, 60% less than Opus 5."
  - "It costs less per token than Opus 5 and uses fewer tokens per task, which nets out to a 40% drop in costs."
  - Source: [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
- **Anthropic docs (qualitative).**
  - "at its default `medium` effort the model matched or beat Claude Opus 5 at `high` effort on such tasks, in fewer steps and with fewer tokens"
  - "tends to finish the same task with fewer tokens"
  - Source: [Prompting Claude Opus 5.5](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-opus-5-5)
- **Customer quotes, all Opus 5.5 vs Opus 5:**
  - **Kiro** (Deepak Singh, VP of Agentic AI): "On a public benchmark of real command-line tasks, Claude Opus 5.5 solved more than Opus 5 while making about 40% fewer calls and using half the tokens." No effort level is stated. — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
  - **Optiver** (Noyan Tokgozoglu): "On our agentic coding tasks, Claude Opus 5.5 matched Opus 5's quality in about half the turns, time and output tokens, cutting the cost of that workload by 40 to 50%." — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
  - **Factory** (Zimu Li): "at medium effort. In our testing it matched Opus 5 on high effort, while using 20 to 25% fewer output tokens." — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
  - **Rogo** (Strib Walker): "At its lowest effort setting, Claude Opus 5.5 beat Opus 5 at high effort on our BigFinance Bench with about 60% fewer output tokens." — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
  - **Box** (Yashodha Bhavnani): "Claude Opus 5.5 used a third of the tokens Opus 5 did, and its answers were 40% less verbose without losing accuracy." — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
  - **Deloitte** (Carl Bennett): "On US consulting analysis, low thinking effort matched its higher thinking settings on half the output". — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
  - **Anthropic internal example** (not a customer): an early tester's 200,000-line audit, "where Opus 5 took over 20 hours and used 2.5x as many tokens". — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)

### Inferences
- The PDF's "about half the tokens ... on coding" most likely draws on the Kiro and Optiver customer quotes, not on an Anthropic measurement at "default medium vs Opus 5 high". Only Factory (20-25% fewer output tokens) and Rogo (low vs high) specify effort settings.
- "About 40% fewer output tokens on analysis work" matches no single source. The closest are:
  - Box: "40% less verbose" answers, with a third of the tokens.
  - Rogo: "60% fewer output tokens" at low effort.
  - Kiro: "40% fewer calls".

  This looks like a blend of these quotes.
- The "40% lower running cost" figure includes the price cut. A 20% lower per-token price combined with a 40% lower total cost implies about 25% fewer tokens (0.6 / 0.8 = 0.75). This is only indicative, because cache-read pricing fell 60% and workload mix matters. The PDF's wording, "Anthropic summarises this [the token savings] as about 40% lower running cost", wrongly suggests the 40% comes from token efficiency alone.
- Note: the PDF's line "Opus 5, which is priced the same as Opus 4.8" is consistent with the sources: "priced at $5 per million input tokens and $25 per million output tokens (the same as Opus 4.8)" — [Anthropic: Claude Opus 5](https://www.anthropic.com/news/claude-opus-5).

### Gaps
- Anthropic publishes no aggregate token-per-task ratio for Opus 5.5 vs Opus 5, and does not say which "typical workloads" its 40% figure covers.

## 8. Caveat: "assumes Opus 5.5 uses as many tokens as Opus 4.8 at the same effort level ... real savings probably larger"

### Takeaway
**Not sound as stated.**
- Anthropic's efficiency claims compare Opus 5.5 at *medium* with Opus 5 at *high*, which are different level names, and against Opus 5, not Opus 4.8.
- At the *same* level name, Anthropic says Opus 5.5 thinks *more* than Opus 5, so it produces more output tokens.
- For its cost model, the PDF runs all models at medium. At equal level names, the evidence points toward Opus 5.5 using as many or more tokens than its predecessor, not fewer.
- The direction of the error is therefore uncertain. The saving is "probably larger" only if you would otherwise have run Opus 4.8 at a *higher* level (high/xhigh, the recommended settings for 4.8) and Opus 5.5 at medium.

### Cited Findings
- **More thinking at the same level.**
  - "At a given level, Claude Opus 5.5 tends to think more per turn than Claude Opus 5 ... If you keep the `effort` value you set for Claude Opus 5, expect longer turns and more output tokens." — [Prompting Claude Opus 5.5](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-opus-5-5)
  - "More thinking per turn at a given effort level." — [What's new in Claude Opus 5.5](https://platform.claude.com/docs/en/models/opus-5-5/whats-new-opus-5-5)
- **Thinking always on vs off by default.** On Opus 4.8, requests without a `thinking` field run without thinking. On Opus 5.5, every request runs with adaptive thinking. "Thinking tokens are billed as output tokens ... so such a workload can produce more output tokens per request." — [Opus 5.5 migration guide](https://platform.claude.com/docs/en/models/opus-5-5/migration-guide)
- **Opus 4.8 vs Opus 5 (same per-token price, shipped defaults, SWE-bench Pro subset).** "Claude Opus 5 then solves 12 more points of tasks at 21% more per solved task. Claude Opus 5 at `low` effort beats Opus 4.8's default on this benchmark for about 30% of its cost per solved task". — [Optimizing for cost and intelligence](https://platform.claude.com/docs/en/about-claude/models/optimizing-for-cost-and-intelligence)
- **Customer evidence the other way (Opus 5 vs 4.8).** One Opus 5 customer quote says Opus 5 reached its trading-benchmark results "using roughly a seventh of the reasoning tokens and under half the latency of Opus 4.8". — [Anthropic: Claude Opus 5](https://www.anthropic.com/news/claude-opus-5)
- **Effort recalibrated across versions.** "Effort levels recalibrated: The token allocation behind each effort level changes on Claude Opus 5.5 compared to Claude Opus 4.7." — [Opus 5.5 migration guide](https://platform.claude.com/docs/en/models/opus-5-5/migration-guide)
- **Opus 4.8 recommended starting point.** "Start with `xhigh` for coding and agentic use cases". — [Effort](https://platform.claude.com/docs/en/build-with-claude/effort)

### Inferences
- The evidence gives no reliable ratio for tokens per task at the same level between Opus 5.5 and Opus 4.8.
- The chain of evidence is mixed:
  - Opus 5.5 thinks more per level than Opus 5.
  - On Anthropic's own SWE-bench Pro subset, Opus 5 did more work per task than Opus 4.8 at defaults (21% more cost at the same price).
  - Some customer quotes show Opus 5 using far fewer tokens than 4.8.
- A better caveat would say:
  - Equal-token assumption: uncertain in both directions. At the same level name Opus 5.5 tends to think more, and unlike Opus 4.8's default it always thinks.
  - Where savings are likely larger: savings are likely larger than modelled only if the comparison is Opus 5.5 at medium against Opus 4.8 at its usual high/xhigh.
- The PDF's cost model puts Opus 4.8 at medium, which is below Anthropic's recommended level for 4.8, and possibly without thinking. That may understate Opus 4.8's real-world token use and therefore understate the savings. The net direction depends on the setup.

### Gaps
- There is no Anthropic measurement of Opus 5.5 vs Opus 4.8 tokens per task at the same effort level. I also found no per-level token multiplier between the models, in docs or news.
