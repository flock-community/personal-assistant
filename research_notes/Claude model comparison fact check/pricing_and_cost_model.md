# Pricing, tokenizer and cost-model claims in "Claude Opus 5.5 vs Opus 4.8 vs Sonnet 4.6" (Sept 2026 PDF)

Research date: 2026-09-28. Primary sources: Anthropic pricing docs, models overview, model deprecations page, Anthropic launch posts. Blocked by egress proxy (could not access): techcrunch.com, marktechpost.com, simonwillison.net, openrouter.ai. Claims attributed to those sites below come only from search-result snippets and are marked as such.

## 1. Are the list prices, batch discount and model status in the PDF correct?

### Takeaway
Every price in the PDF table is correct against Anthropic's pricing page, as are the 50% batch discount and the Opus 5.5 release date (22 Sep 2026). "Legacy" for Opus 4.8 and Sonnet 4.6 matches the models overview, but the deprecations table lists both as "Active" with no retirement date set. For optional context: the current Sonnet is Claude Sonnet 5 ($2/$10, cache read $0.20). The user has confirmed that comparing against Sonnet 4.6 is deliberate, so its absence is not an error in the PDF.

### Cited Findings
- Pricing table (verbatim rows): "Claude Opus 5.5 | $4 / MTok | $5 / MTok | $8 / MTok | $0.20 / MTok | $20 / MTok"; "Claude Opus 4.8 | $5 / MTok | $6.25 / MTok | $10 / MTok | $0.50 / MTok | $25 / MTok"; "Claude Sonnet 4.6 | $3 / MTok | $3.75 / MTok | $6 / MTok | $0.30 / MTok | $15 / MTok" (columns: base input, 5m cache write, 1h cache write, cache hits, output). All match the PDF. — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Opus 5.5 cache-read footnote: "Cache hits and refreshes on Claude Opus 5.5 are priced at 0.05x the base input price." All other models except Fable/Mythos 5.1 use 0.1x. — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Batch: "The Batch API allows asynchronous processing of large volumes of requests with a 50% discount on both input and output tokens." Batch rates are Opus 5.5 $2/$10, Opus 4.8 $2.50/$12.50, Sonnet 4.6 $1.50/$7.50, Sonnet 5 $1/$5. — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Opus 5 has the same prices as Opus 4.8: "Claude Opus 5 | $5 / MTok | $6.25 / MTok | $10 / MTok | $0.50 / MTok | $25 / MTok". — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- **Sonnet 5** row: "$2 / MTok | $2.50 / MTok | $4 / MTok | $0.20 / MTok | $10 / MTok". Footnote 3: "The $2/$10 per million input/output token pricing for Claude Sonnet 5, announced at launch as introductory pricing through August 31, 2026, is now the standard price. The previously scheduled increase to $3/$15 per million input/output tokens on September 1, 2026 will not occur." — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Other current prices: Fable 5.1 $10/$50 (cache read $0.25), Haiku 4.5 $1/$5 (cache read $0.10). Mythos 5.1 is limited-availability at $10/$50. — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Current lineup in the models overview: Claude Fable 5.1, Claude Opus 5.5, Claude Sonnet 5 and Claude Haiku 4.5. "Legacy models (still available): Claude Fable 5, Claude Opus 5, Claude Opus 4.8, Claude Opus 4.7, Claude Opus 4.6, Claude Opus 4.5, Claude Sonnet 4.6, Claude Sonnet 4.5." The page also says "start with Claude Opus 5.5 for most workloads". Sonnet 5 is described as "The best combination of speed and intelligence", with default effort `high`. — [Models overview](https://platform.claude.com/docs/en/about-claude/models/overview)
- Deprecations table: claude-opus-4-8 is "Active", not sooner than May 28, 2027. claude-sonnet-4-6 is "Active", not sooner than February 17, 2027. claude-sonnet-5 is "Active", not sooner than June 30, 2027. claude-opus-5-5 is "Active", not sooner than September 22, 2027. None of these is deprecated. — [Model deprecations](https://platform.claude.com/docs/en/about-claude/model-deprecations)
- The same page defines "Legacy: The model will no longer receive updates and may be deprecated in the future." — [Model deprecations](https://platform.claude.com/docs/en/about-claude/model-deprecations)
- Opus 5.5 release date "September 22, 2026", priced at $4 input / $20 output / $0.20 cache reads / $5 cache writes. — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
- Sonnet 5 launched June 30, 2026, and its $2/$10 intro price is now permanent. — [Anthropic: Claude Sonnet 5](https://www.anthropic.com/news/claude-sonnet-5). Also reported by [TechCrunch (Jun 30 2026, search snippet only)](https://techcrunch.com/2026/06/30/anthropic-launches-claude-sonnet-5-as-a-cheaper-way-to-run-agents/). A search summary says Anthropic confirmed on Aug 10, 2026 that the increase was cancelled ([explainx.ai, snippet only](https://www.explainx.ai/blog/anthropic-sonnet-5-permanent-pricing-august-2026)).
- Sonnet 5 "approach[es] Opus 4.8 'at lower prices'", with cost-performance curves showing it can match Opus 4.8 on some tasks at medium effort. — [Anthropic: Claude Sonnet 5](https://www.anthropic.com/news/claude-sonnet-5) (quotation as summarised by the fetch tool)
- The PDF cites a Marktechpost article titled "Claude Sonnet 5 vs Sonnet 4.6 vs Opus 4.8". The article could not be fetched (egress blocked).

### Inferences
- The price table is accurate. Where the PDF says "Legacy", it matches the models-overview wording, but it could mislead: Anthropic still lists both models as Active and has set no retirement date.
- Choosing Sonnet 4.6 as the comparison model is deliberate, according to the user (they still use it). As optional context only: Sonnet 5 uses the same new tokenizer as Opus 5.5, so a like-for-like comparison with it needs no tokenizer adjustment.

### Gaps
- The TechCrunch Opus 5.5 article and the Marktechpost article could not be read (egress blocked). Their figures are unverified.
- claude.com/pricing was not fetched separately. The platform docs pricing page says it defers to claude.com/pricing for "the most current pricing".

## 2. Relative-price claims (Opus 5.5 vs Opus 4.8; cache reads vs Sonnet 4.6; "Opus 5 priced the same as Opus 4.8")

### Takeaway
All four claims are correct. Anthropic states the 20%/60%/40% figures relative to Opus 5, not Opus 4.8, but the two models have identical prices, so the PDF's framing holds. Opus 5.5 cache reads ($0.20) are cheaper than Sonnet 4.6's ($0.30), and remain cheaper (about $0.25 equivalent) after the tokenizer adjustment. They cost exactly the same as Sonnet 5's ($0.20).

### Cited Findings
- "Input and output tokens are $4 and $20 per million, 20% less than Opus 5." — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
- "Cache reads (which make up the majority of agentic and coding work costs) are $0.20 per million tokens, 60% less than Opus 5." — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
- "It costs 40% less to run than Opus 5." The post also says: "Claude Opus 5.5 matched Opus 5's quality in about half the turns, time and output tokens, cutting the cost of that workload by 40 to 50%." — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)
- Opus 5 pricing: "$5 per million input tokens and $25 per million output tokens (the same as Opus 4.8)". Opus 5 was released July 24, 2026. — [Anthropic: Claude Opus 5](https://www.anthropic.com/news/claude-opus-5); confirmed by [pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Arithmetic check: $4 vs $5 and $20 vs $25 are each −20%. $0.20 vs $0.50 is −60%. The 5-minute cache write is also −20% ($5 vs $6.25).

### Inferences
- "20% cheaper per input/output token and 60% cheaper on cache reads" vs Opus 4.8 is correct, because Opus 4.8 and Opus 5 have identical rates.
- "Opus 5.5's cache reads are cheaper than Sonnet 4.6's" is correct: $0.20 vs $0.30 list. With the PDF's own 1.25x tokenizer factor, Sonnet 4.6 is equivalent to $0.30/1.25 = $0.24 per new-tokenizer MTok, still above $0.20. It is not a distinction against Sonnet 5, which also charges $0.20.
- The PDF's statement that "Anthropic summarises this as about 40% lower running cost than Opus 5, which is priced the same as Opus 4.8" is accurate. Note that the 40% figure depends partly on token efficiency, not on price alone.

### Gaps
- None material.

## 3. Tokenizer claim ("Opus 4.8 and 5.5 count roughly 1.0-1.35x as many tokens as Sonnet 4.6 ... The model uses about 1.25x")

### Takeaway
Mostly correct. Anthropic says the new tokenizer (Opus 4.7 and later, which includes Opus 4.8, Opus 5, Opus 5.5 and Sonnet 5) produces "roughly 1.0–1.35×" as many tokens as before. The current pricing page says "approximately 30% more". Sonnet 4.6 uses the old tokenizer. The PDF's 1.25x is within the range but slightly below Anthropic's current ~1.30 headline figure. Independent measurements (Simon Willison, OpenRouter) found some text above 1.35x.

### Cited Findings
- "Claude 4.7 and later models and Claude Mythos Preview use a newer tokenizer that contributes to their improved performance on a wide range of tasks. This tokenizer produces approximately 30% more tokens for the same text. The exact increase depends on the content and workload shape. Claude Sonnet 4.6 and earlier models use the previous tokenizer." — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- "Opus 4.7 uses an updated tokenizer that improves how the model processes text. The tradeoff is that the same input can map to more tokens—roughly 1.0–1.35× depending on the content type." — [Anthropic: Claude Opus 4.7](https://www.anthropic.com/news/claude-opus-4-7)
- Sonnet 5 launch post: "The same input can map to more tokens: roughly 1.0–1.35× depending on the content type". This confirms Sonnet 5 uses the new tokenizer. — [Anthropic: Claude Sonnet 5](https://www.anthropic.com/news/claude-sonnet-5)
- Models overview: "1M tokens is roughly 555k words ... on the current tokenizer (introduced with Claude Opus 4.7); models before it fit about 750k words in 1M tokens". 750/555 ≈ 1.35x. — [Models overview](https://platform.claude.com/docs/en/about-claude/models/overview)
- Independent measurements (from search snippets only; the pages were blocked): Simon Willison measured 1.46x more tokens on a text system prompt for Opus 4.7 vs 4.6, 1.08x on a text-heavy PDF and 3.01x on a large image. — [Simon Willison, Apr 20 2026 (snippet)](https://simonwillison.net/2026/Apr/20/claude-token-counts/). OpenRouter reported 32–34% more tokens on 10K+ token prompts and 42–45% on small prompts, with actual cost increases of 12–27% — [OpenRouter analysis (snippet)](https://openrouter.ai/blog/insights/opus-47-tokenizer-analysis/).

### Inferences
- The direction and range of the claim are correct. Using 1.25x slightly favours Sonnet 4.6. With ~1.30–1.35x, as Anthropic's current wording and independent code/text measurements suggest, Sonnet 4.6's effective cost falls another ~4–8%, and the Opus 5.5 premium over Sonnet 4.6 rises from ~34% to roughly 39–44%.
- The Opus-vs-Opus comparison is unaffected, because Opus 4.8 and Opus 5.5 share the tokenizer.
- Sonnet 5 needs no tokenizer adjustment against Opus 5.5.

### Gaps
- Anthropic has published no specific figure for Opus 5.5 vs Opus 4.8 tokenizer parity. The assumption that they are the same rests on "Claude 4.7 and later models" sharing the newer tokenizer.

## 4. Cost model: arithmetic and plausibility of the assumptions

### Takeaway
The PDF's arithmetic reproduces exactly: $133 / $278 / $178 per developer-month, $0.96M / $2.00M / $1.28M per year, a 35.9% saving vs Opus 4.8 ($60k/month, $0.72M/year), and a 33.6% premium over Sonnet 4.6 ($27k/month, $0.32M/year, $44.8/dev/month). "Most of the saving comes from cache reads" is true: cache reads account for 66% of the Opus 4.8 to Opus 5.5 saving. As optional context, Sonnet 5 at list prices under the same assumptions comes to $111/dev/month ($0.80M/year). The 92% cache-read share is plausible, perhaps slightly low. 125K output per day is plausible, and the resulting ~$9–14/day is in line with Anthropic's published ~$13/active day average.

### Cited Findings (inputs)
- Prices as in section 1 — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Anthropic's Claude Code cost guidance: "Across enterprise deployments, the average cost is around $13 per developer per active day and $150-250 per developer per month, with costs remaining below $30 per active day for 90% of users." — [Claude Code docs: Manage costs](https://code.claude.com/docs/en/costs)
- The same page gives an example session: "claude-sonnet-4-6: 1.2k input, 5.3k output, 940.0k cache read, 50.0k cache write ($0.55)". That is ≈94.8% cache reads, 5.0% cache writes, 0.1% uncached input, and output ≈0.5% of input. Its example cache line reads "91% of input tokens from cache". — [Claude Code docs: Manage costs](https://code.claude.com/docs/en/costs)
- A secondary source says "a well-cached active session should have a hit rate around 90%" — [DEV Community: Mastering Cache Hits in Claude Code (snippet)](https://dev.to/kitaekatt/mastering-cache-hits-in-claude-code-5648)
- The Opus 5.5 launch post says cache reads "make up the majority of agentic and coding work costs". — [Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)

### Re-computation (my calculation; script run 2026-09-28)
Assumptions as in the PDF: 12M input tokens per developer-day, split into 92% cache read, 3% 5-minute cache write and 5% uncached input; 125K output; 20 days; 600 developers. Sonnet 4.6 input and output are both divided by 1.25. That is required to reproduce $133.

| Model | $/dev-day | $/dev/month | $/month (600) | $/year (600) | PDF figure |
|---|---|---|---|---|---|
| Sonnet 4.6 (÷1.25 tokenizer) | 6.67 | 133.39 | 80.0k | 0.96M | $133 / $80k / $0.96M ✔ |
| Opus 4.8 | 13.89 | 277.90 | 166.7k | 2.00M | $278 / $167k / $2.00M ✔ |
| Opus 5.5 | 8.91 | 178.16 | 106.9k | 1.28M | $178 / $107k / $1.28M ✔ |
| Sonnet 5 (optional context) | 5.56 | 111.16 | 66.7k | 0.80M | — |
| Opus 5 (legacy; same price as 4.8) | 13.89 | 277.90 | 166.7k | 2.00M | — |
| Haiku 4.5 (÷1.25, for reference) | 2.22 | 44.46 | 26.7k | 0.32M | — |
| Fable 5.1 (for reference) | 19.51 | 390.20 | 234.1k | 2.81M | — |

- Opus 5.5 vs Opus 4.8: −35.9%, −$59.8k/month, −$0.718M/year. The PDF's "~36%, $60k, $0.72M" is correct.
- Opus 5.5 vs Sonnet 4.6: +33.6%, +$26.9k/month, +$0.322M/year, +$44.8/dev/month. The PDF's "~34%, $27k, $0.32M, $45" is correct.
- (Optional context) Opus 5.5 vs Sonnet 5: +60.3%, +$40.2k/month, about +$0.48M/year, +$67/dev/month.
- Breakdown of the Opus 4.8 to 5.5 saving per developer-day ($4.98 total): cache reads $3.31 (66%), output $0.62 (13%), uncached input $0.60 (12%), cache writes $0.45 (9%). **"Most of the saving comes from cache reads" is true.**
- Opus 5.5 cost composition per day: cache reads $2.21 (25%), output $2.50 (28%), uncached input $2.40 (27%), cache writes $1.80 (20%). Cache reads are not the largest line for Opus 5.5 itself.

### Sensitivity (my calculation)
- **No tokenizer adjustment for Sonnet 4.6**: Sonnet 4.6 rises to $167/dev/month ($1.20M/year).
- **Anthropic's example-session mix** (~95% reads, 5% writes, ~0% uncached, output ≈0.53% of input, i.e. ~64K/day): per dev/month is Sonnet 4.6 $107, Opus 4.8 $223, Opus 5.5 $133, Sonnet 5 $89. Opus 5.5 vs 4.8 is −40%.
- **Output ×3 (375K/day)**: Sonnet 4.6 $193, Opus 4.8 $403, Opus 5.5 $278, Sonnet 5 $161. Opus 5.5 vs 4.8 narrows to −31%, because the output discount is only 20%.

### Inferences
- **92% cache reads**: plausible, if anything slightly conservative. Anthropic's own Claude Code example shows ~95% cache reads and a "91% of input tokens from cache" example, and third parties cite ~90%. The 5% uncached-input remainder is high relative to Anthropic's example (~0.1%). This inflates costs, mostly for Opus models and at the full input price. The 3% cache-write share is lower than the example (5%).
- **125K output per day**: plausible. It gives an output/input ratio of ~1.04%, versus ~0.5% in Anthropic's example session. Resulting costs of $6.67–$13.89/dev-day sit around Anthropic's "$13 per developer per active day" enterprise average. The Opus 5.5 figure of $178/month falls inside the stated "$150-250 per developer per month" range. These are illustrative figures, as the PDF itself says.
- **The PDF's caveat that "real savings are probably larger" is reasonable.** Anthropic claims Opus 5.5 at medium uses about half the output tokens and turns of Opus 5 on some workloads ([Anthropic: Claude Opus 5.5](https://www.anthropic.com/news/claude-opus-5-5)). Those claims compare against Opus 5, not Opus 4.8, and are workload-specific.
- The user has confirmed that choosing Sonnet 4.6 as the comparison model is deliberate, so it is not flagged here. The Sonnet 5 row and the Opus 5.5 vs Sonnet 5 figure above are optional context only, computed from list prices and this synthetic workload. They do not capture the user's real-world experience with Sonnet 4.6.
- **One internal inconsistency**: the PDF says Sonnet 4.6 is "cheaper mainly because its tokenizer produces fewer tokens and its output price is lower". In the model, Sonnet 4.6's input list price ($3 vs $4) and cache-write price ($3.75 vs $5) are also lower. Only cache reads favour Opus 5.5.

### Gaps
- No independent, published dataset of per-developer token mix (cache-read share, output per day) for coding agents was found. Plausibility rests on Anthropic's own docs example and averages.
- The model does not include 1-hour cache writes ($8 on Opus 5.5 vs $10 on Opus 4.8). Claude Code on subscriptions and some API setups use them, which would raise cache-write costs.

## 5. Caveats: "Prices are Anthropic first-party API list rates. Bedrock/Vertex pricing and enterprise discounts are not included."

### Takeaway
Accurate but incomplete. Bedrock and Google Cloud set their own prices, and their regional endpoints cost 10% more. The caveat also omits the 1.1x US data-residency multiplier on the first-party API, Anthropic-operated marketplaces (Claude Platform on AWS, Microsoft Foundry) billed at first-party rates, and fast-mode premiums.

### Cited Findings
- "Claude models are available on Amazon Bedrock and Google Cloud. For official pricing, visit: Amazon Bedrock pricing ... Google Cloud pricing". Also: "Regional and multi-region endpoints include a 10% premium over global endpoints." — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- "For Claude 4.6 and later models, specifying US-only inference through the inference_geo parameter incurs a 1.1x multiplier on all token pricing categories". This applies to Sonnet 4.6, Opus 4.8, Opus 5.5 and Sonnet 5. — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Claude Platform on AWS and Microsoft Foundry rate "token usage in USD at standard per-model, per-feature rates" and convert it to CCUs at $0.01. — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Fast mode: Opus 5.5 $8/$40, Opus 5 / Opus 4.8 $10/$50. — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- "Volume discounts may be available for high-volume users. These are negotiated on a case-by-case basis." — [Anthropic pricing docs](https://platform.claude.com/docs/en/about-claude/pricing)
- Claude Code on Team/Enterprise plans draws from per-seat allowances rather than per-token API billing. — [Claude Code docs: Manage costs](https://code.claude.com/docs/en/costs)

### Inferences
- The caveat is correct as written. A 600-developer organisation would likely use Claude Code on Team/Enterprise seats or have negotiated rates, so list-rate API costs are an upper-bound illustration.
- If US-only inference is required, all figures rise by 10%.

### Gaps
- Bedrock and Vertex pages were not checked for per-model prices.
