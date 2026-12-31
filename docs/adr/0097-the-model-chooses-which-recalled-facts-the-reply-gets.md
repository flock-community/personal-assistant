# The model chooses which recalled Facts the reply gets

Amends ADR 0015 and ADR 0017.

## Context

- Rank fusion orders the matched Facts by rank (ADR 0017). A rank does not tell whether a Fact helps the reply, so part
  4 was filled up to its limit and its token cap with whatever a search returned.
- The maximum cosine distance of 0.55 was a guess (ADR 0017). Measured with Qwen3-Embedding-0.6B, it leaves out Facts
  that answer the Message, above all across Dutch and English. At 0.75 every expected Fact passes, and so many others
  that almost no question without an answer gets an empty part 4.
- A rule on distances alone was built and measured first. It won on the cases it was chosen on, 62 of 64 against 56, and
  lost on cases it had not seen, 60 of 72 against 64.
- The chat model is local. A short call to it takes about half a second on the Mac.

## Decision

Before each reply the chat model gets today's date, a numbered list of candidate Facts with their dates, the user's
earlier turns, the assistant's last reply and the newest batch, and answers with the numbers of the Facts the reply
needs, or with none. The candidates are the `context.recall.candidates` (default 20) best Facts of the rank fusion at
any distance, then every Fact Recall matched without the choice, with the linked Facts of ADR 0007. The reply gets the
chosen Facts, in the order of the ranking, then the other current Facts of each person a chosen Fact is about (ADR
0007).

When the call fails, takes more than 5 seconds, or gives any other text, the reply gets every match, as before this ADR.
Extraction reads the conversation the reply had, and its list of known Facts still holds every match. The matching
Threads of part 3 also come from every match. `context.recall.choose` switches the choice off. Both are Harness Settings
(ADR 0036).

## Why

- "Does this help to answer that" is a question about meaning. The distance of the Facts that help and of those that do
  not overlap, so no limit on it separates them.
- The model that writes the reply is already loaded. There is no second model to download, to keep in memory or to tune.
- The answer can only name Facts from the list, so the worst result is a wrong selection, never an invented Fact.
- For a guest, the model names one Fact and can leave out the allergy. A missing Fact does more harm than one too many,
  so the person's other Facts follow. On the cases that led to this rule, 52 of 58 needed Facts reach the reply with it,
  47 with the choice alone, and 47 without the choice.
- Extraction can supersede only a Fact it sees (ADR 0015), so its list must not shrink.

## Considered options

- **A rule on distances.** Rejected. See Context.
- **A larger maximum distance alone.** Rejected. At 0.65 it brings two to three times as many unrelated Facts.
- **A lower limit.** Rejected. It cuts the Facts a question with several answers needs, and still fills part 4 when
  nothing fits.
- **A reranking model.** Not chosen. It needs a download and memory next to the chat model, and its score needs a limit
  again. It is the option to measure when half a second is too long.
- **The model writes the search query.** Still rejected (ADR 0015). Here it chooses among results that the backend
  found.
- **Leave the linked Facts out of the choice.** Rejected. A Message that only shares a topic with one Fact about a
  person then brings all of them.

## Consequences

- Each reply starts about half a second later on the Mac. The time grows with the list, so the model is offered at most
  60 Facts, which take about 1.4 seconds. The cost on llama-server is not measured.
- A Fact the model wrongly leaves out does not reach the reply, although the search found it.
- Measured on two case sets the choice had not seen, 113 of 132 cases pass against 80 before it, and 46 unexpected Facts
  reach the reply instead of 1,581. Almost all of the gain in cases is in those where no Fact helps: 40 of 40 against
  11. The cases that need Facts pass 73 of 92 against 69, so the choice removes noise and does not find much more.
- An Extraction that is run again searches again for its matches up to the time of the reply, because the reply keeps
  only the Facts it got. Its part 3 names the Threads of those Facts only.
- Of each part of the conversation the choice reads the last 2,000 characters, so a question at the start of a longer
  Message can be missed.
- A question that needs Facts whose words are far from it, such as the diet of a guest who is not named, still misses
  them. Neither 40 candidates nor a less strict instruction changed that.
- The find step of Erase and the related pages of a mail use the search without the choice, so they do not change.
- The prompt belongs to the chat model. Measure again with `make eval-recall` before a change of model.
