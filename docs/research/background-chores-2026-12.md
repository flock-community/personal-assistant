# Background Chores: what the evidence says (2026-12-30)

Background for ADR 0100. Three searches fed it: published papers, products and documentation, and our own code.

How far each source was checked:

- **Figures checked**: we read the abstract and found the quoted figure in the text of the paper or its abstract.
- **Read once**: a research agent read the page. Nobody read it a second time.

Most papers from 2026 are preprints. None tests our exact case: personal questions, a model of 26 to 35B and room for
16,000 tokens.

## 1. Local models are good at small steps and poor at long tasks

- *AgentFloor* (Karmakar and Chatterjee, 2026, [arXiv 2605.00334](https://arxiv.org/abs/2605.00334)). Figures checked.
  Share of tasks that gemma4:26b passed: one tool call 96%, two calls in a row 72%, choose by a result 59%, the next
  harder group 32%, long tasks under fixed conditions 0%. GPT-5 passed 10% of the last group. The 30 tasks are made up,
  and the groups get harder in more ways than length.
- *Beyond pass@1* (Khanal et al., 2026, [arXiv 2603.29231](https://arxiv.org/abs/2603.29231)). Figures checked. Qwen3
  30B went from 75.8% on short tasks to 34.3% on very long ones. Notes the model decides to write itself did not help
  any of 10 models on long tasks.
- *τ-bench* (Yao et al., 2024, [arXiv 2406.12045](https://arxiv.org/abs/2406.12045)). Read once. A model that solved
  over 60% of shop tasks once solved under 25% in all 8 of 8 tries. This is why ADR 0100 runs each test question 8
  times.

**What we do with it:** the program chooses the next step, and the model gets one small task at a time.

## 2. Program or model in charge: the evidence is mixed

- *HESP* (Liu et al., 2026, [arXiv 2609.33446](https://arxiv.org/abs/2609.33446)). Figures checked. With the program in
  charge, a 7B model went from 0.125 to 1.000 of cases completed. One model never stopped by itself; a stop by the
  program raised it from 0 to 0.917. **Against us:** the choices of the 32B model were better than random ones, by
  0.222. The test has one made-up domain.
- *AutoSE* (Gupta et al., 2026, [arXiv 2612.41927](https://arxiv.org/abs/2612.41927)). Figures checked. Fixed steps
  were no better than a free loop on ordinary coding tasks. On long tasks a 27B model passed 29% of the target tests
  against at most 1.9%, and completed no task.
- *Do Agents Need to Plan Step-by-Step?* (Otani et al., 2026, [arXiv 2605.08477](https://arxiv.org/abs/2605.08477)).
  Abstract checked. A plan made first was as accurate as a decision at each step, with 2 to 3 times fewer tokens.

**What we do with it:** start with the program in charge, and measure a free loop against it later.

## 3. Knowing when to stop

- *Agentic Abstention* (Luo et al., 2026, [arXiv 2606.28733](https://arxiv.org/abs/2606.28733)). Figures checked. On
  questions without an answer, Gemma-4-31B-it had stopped in about 34% of cases after 10 turns.
- Products disagree. Hermes removed its limits on steps because they cut off long work. Anthropic calls a limit
  [common](https://www.anthropic.com/engineering/building-effective-agents). Read once.

**What we do with it:** fixed limits, and an answer that names what was not read.

## 4. Going on after a crash

- *Measuring Session State Recovery for Crashed LLM Agents* (Suneja et al., 2026,
  [arXiv 2612.00477](https://arxiv.org/abs/2612.00477)). Figures checked. Gemma-4-26B-A4B on llama.cpp. Going on from
  saved results gave the same outcome as no crash. Without them 78% and 95% of runs recovered in two tests, at 22 to 25%
  more tokens. The crashes fell between calls to the model, never during a tool call.
- *Where Does Exactly-Once Live?* (Li, 2026, [arXiv 2609.29095](https://arxiv.org/abs/2609.29095)). Abstract checked.
  When the first request could still be under way, strong models did the same act twice in 56% of cases.
- *ARIES* ([Mohan et al.](https://web.stanford.edu/class/cs345d-01/rl/aries.pdf)): write down a change before making
  it. *End-to-End Arguments* ([Saltzer et al.](https://web.mit.edu/Saltzer/www/publications/endtoend/endtoend.pdf)):
  only the application can recognise its own repeated request. Read once.
- [Temporal](https://docs.temporal.io/activity-definition), [DBOS](https://docs.dbos.dev/architecture) and others repeat
  a step that has no saved result and ask the developer to make that safe. None we read claims to know whether an
  outside act happened just before a crash. Read once.
- [Pi durable](https://github.com/earendil-works/pi/blob/main/packages/durable/README.md) is the closest product. It
  saves the intent first, repeats only tools marked safe, and reports the others as interrupted. Read once.

**What we do with it:** save before and after each step, repeat reads only, never repeat an act by ourselves.

## 5. What users need

- *Fostering Appropriate Reliance on Large Language Models* (Kim et al., CHI 2025,
  [arXiv 2502.08554](https://arxiv.org/abs/2502.08554), 308 people). Abstract checked. Explanations raised reliance on
  right and wrong answers. Sources lowered reliance on wrong ones.
- *Comparing Human Oversight Strategies for Computer-Use Agents* (Chen et al., 2026,
  [arXiv 2604.04918](https://arxiv.org/abs/2604.04918), 48 people). Figures checked. Users blocked 29 of the 138
  problem actions that were carried out. An Approval alone does not protect the user.
- *Disruption and Recovery of Computing Tasks* ([Iqbal and Horvitz,
  2007](https://erichorvitz.com/CHI_2007_Iqbal_Horvitz.pdf)). Read once. After an email alert, people needed about 16
  minutes to return to their work.
- Single reports by users, not rates: work
  [lost without notice after sleep](https://github.com/anthropics/claude-code/issues/63023), a task
  [marked completed with nothing done](https://community.openai.com/t/1427393), and
  [Stop that did not stop](https://forum.cursor.com/t/169723). Read once.

**What we do with it:** quotes with links, a count made by the program, a clear end state, and a quiet progress card.

## 6. Text from strangers

- *Design Patterns for Securing LLM Agents against Prompt Injections* (Beurer-Kellner et al., 2025,
  [arXiv 2506.08837](https://arxiv.org/abs/2506.08837)). Read once. After a model has read text from a stranger, that
  text must not be able to cause an act. One pattern reads each text in its own call with a fixed form of answer.

**What we do with it:** the model that reads has no tools, and returns only passages the program can find in the text.

## 7. Our own code (at `15afa057`)

- A chat reply makes at most 4 calls besides changes to Tasks and Events (`MAX_CALLS_PER_TURN`, `reply.rs`).
- The results of its calls are stored only together with the reply. After a restart, a Message without a reply is not
  picked up again (`resume_pending_extractions`, `reply.rs`).
- A result is cut to 1,500 tokens when it is stored, not while the model works with it (`reply.rs`). A mail of 30,000
  characters is about 8,600 tokens by our own estimate, so two of them exceed the window of 16,000.
- A Disclosure is saved before a call is sent, and says nothing about how the call ended (`outbound.rs`).
- The database sets no option for how a commit reaches the disk (`persistence.rs`). A commit survives a crash of the
  backend. On macOS the last commits [can be lost when the power fails](https://sqlite.org/pragma.html#pragma_fullfsync).
  For reads this only repeats a step. A Chore that acts must solve this first.

### Found on the way, outside ADR 0100

Read in the code by a research agent, not reproduced. In a turn that goes on after an Approval, a crash at the wrong
moment can repeat a later call under a standing Approval, or an approved change to a Task.

## 8. Not known

- How well our models do these steps. ADR 0100 has the test.
- Which limits are right. The numbers in ADR 0100 are starting values.
- The time one step takes on the user's laptop.
