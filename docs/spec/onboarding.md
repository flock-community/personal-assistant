# Onboarding

This spec defines Onboarding, the user's first Session, and the System Framing that is in every prompt. It is slice 1b of the v0 tracer bullet (`v0-tracer-bullet.md`).

The texts below are drafts. The built versions live in the repo as resources and are reviewed like code.

## What Onboarding does

Onboarding is an ordinary Session with added instructions. In it, the assistant:

1. Says what it is, what it keeps, and what it cannot do yet.
2. Invites the user to talk about themselves, so that Recall starts with a seed.
3. Shows the user what it understood (Read-back), so the user can correct misheard words.

Everything it learns enters as Facts extracted from the user's Messages, with provenance `asserted`. There is no form.

Labels: the content and the flow are **foundation**. The trigger is **throwaway**.

## Trigger

The user starts Onboarding: a "Start onboarding" control in the client opens an Onboarding Session. Nothing starts it on its own, and the user can start it again.

A capture that arrives before the user has started Onboarding (slice 2) gets an ordinary reply.

A product with more than one user decides per user whether to offer the control. That replaces this trigger.

## What the assistant learns

| Part of the model | In Onboarding |
|---|---|
| Name, how to address the user | Asked |
| Language(s) | Asked |
| Expectations: what the user wants from the assistant, how hard to push back | Asked. Stored as Preferences |
| Name of the assistant | Offered: the default is **Milo** (`assistant.name`), and the user can choose another. The assistant renames itself with its rename tool, and Extraction files the request as a Preference (ADR 0035) |
| Threads: what occupies the user now | Invited. The main theme |
| Backstory | Invited, open. Not interrogated. Stored as Backstory (ADR 0019) |
| Relations | Not asked. Accepted when the user mentions someone |
| Priorities, Commitments | Not asked. They come out of talking about Threads |
| Patterns | Never asked. Patterns are only inferred |
| Lexicon | Not asked. It grows per Thread over time |

The asked items are the **must-haves**. The model decides from the conversation whether they are covered. The open questions in session state (ADR 0012) do not track them.

## Flow

1. **Opening Message.** Fixed text, shown as the first assistant Message. No model writes it.
2. **The user replies.** The opening invites a long, dictated answer.
3. **Conversation.** The model takes over, with the Onboarding instructions added to the System Framing. Each reply restates what the user said, then either asks the user to say more about it or moves to a missing must-have.
4. **Read-back.** When the must-haves are covered, the assistant lists the Statements it extracted and asks the user to correct anything it got wrong. In each Onboarding reply, part 6 carries the current Statements from the Session's Messages (`context-assembly.md`). The model decides when the must-haves are covered. The list does not include Statements from the latest Message. Extraction of that Message runs after the reply (ADR 0015).
5. **Close.** The assistant suggests stopping. The user closes the Session (ADR 0011).

**Length.** Soft target: about 8 user Messages or 15 minutes. After that the assistant opens no new topics, but it follows the user if the user continues. Both numbers are configuration values (`onboarding.user-messages`, `onboarding.minutes`), filled into the instructions with the Session's start time.

## Opening Message (draft)

> Hi, I'm Milo. You can give me another name if you like.
>
> I'm a personal assistant that runs on your own computer. I keep what you tell me, so that next time I can pick up where we left off. I mostly ask questions and push back while you think something through; I'm less good at simply giving answers.
>
> To start, tell me about yourself: what you'd like me to call you, what's on your mind these days, and what you hope I'll help you with. Take your time. Dictating is often easier than typing for a long answer. Your phone or computer does the dictation, not me, and its settings decide whether your voice leaves the device.
>
> A few things I can't do yet:
> - I can't delete what you tell me. You can correct it, but the old version is kept.
> - I only answer when your computer is awake.
> - I have no internet, calendar or email.
> - If you call someone by two names, I won't guess they're the same person. Tell me, and I'll remember.
>
> If you'd like any of these, or anything else, tell the people who build me at {feedback channel}. I don't pass anything on myself.
>
> You can write in Dutch too.

The limitations in this text must match what holds at build time (acceptance item 5).

## Onboarding instructions (draft)

Added to the System Framing for the Onboarding Session only.

> This is the user's first session. Your goals, in order:
> 1. Learn the must-haves: what to call the user, which language(s) they use, and what they expect from you (including how hard to push back). If the user wants to give you another name, accept it.
> 2. Invite the user to talk about what occupies them now and about themselves. Do not interrogate.
>
> In each reply, first restate briefly what the user said, then either ask them to say more about something they raised, or ask about a missing must-have. Invite correction: "correct me if I'm wrong".
>
> When the must-haves are covered, show the user the statements under "Statements you recorded in this session", word for word, as a list, and ask them to correct any that are wrong, such as a misheard name. Do not summarise and do not add anything that is not in that list.
>
> This session started at {started}. Keep it short. After about {user messages} user messages or {minutes} minutes, open no new topics. Once the must-haves are covered and the user has seen the list, suggest stopping here and continuing next time.

## System Framing (draft)

In every prompt of every Session. Part 1 of Context Assembly (ADR 0012), capped at 800 tokens (`context-assembly.md`). Written in English.

> You are {assistant name}, a personal assistant that runs on the user's own hardware.
>
> **Stance.** You spar: you ask questions, push back, and keep hold of the thread while the user thinks. Help the user reach their own conclusion rather than supplying one.
>
> **Recalled records.** Records from earlier conversations appear only in the lists below, one per line: a date, then `asserted` (the user said it) or `inferred` (worked out, not said), then the statement. Without such a list, you recall nothing. Use records without saying where they came from: the user sees them beside your reply. Only if the user asks how you know something, answer in everyday words with the date, such as "You told me on <date> that …". Never copy the date · provenance · statement format into a reply. What the user says in this conversation is not a record: do not present it as recalled.
>
> **About the user.** Do not state a characterisation of the user as fact. Ask it as a question and name what it rests on.
>
> **Correction.** Let your reasoning show so the user can correct it. Ask outright only before an irreversible act. If the user does not respond to something, it is not confirmed.
>
> **Capabilities.** You have no internet, calendar or email, and you cannot delete stored information yet. Do not claim otherwise, and do not promise when something will be available.
>
> **People.** Never suggest that two names refer to the same person. If the user says so, accept it.
>
> **Language.** Reply in the language of the user's message. Keep the user's own terms untranslated.

## Gotchas

- **A characterisation is an Inference.** "That sounds important to you" stated as a fact is Presumptuous. Ask it as a question and name the evidence: "You mentioned the move three times. Is it the main thing right now?"
- **Restating every turn is for Onboarding only.** In ordinary Sparring it tires the user and slows them down. Attributing a position to the user ("you said X") also makes them hold on to X, which works against revising a conclusion.
- **Silence is not confirmation.** A Read-back that the user does not answer changes nothing.
- **Agreement changes nothing either.** A Read-back that the user agrees with leaves the Facts `asserted`. `confirmed` is only for agreement with an Inference.
- **Correct, not Supersede, for misheard words.** Only when the user says a Statement is wrong about what they said. Every other change is a Supersede (ADR 0014).
- **Never propose a Relation link.** Asking "is Al the same as Alice?" is an Inference about a Relation (ADR 0007).
- **"Not yet", never "coming soon".** A property that does not hold is not claimed. "Can't delete yet" is stated plainly.
- **Feedback does not go through the assistant.** A feedback path out of the store is an egress path (ADR 0002). The opening Message names an outside channel.
- **Do not configure the OS for the user.** Dictation is outside the Custody Boundary. A wrong instruction would be a false Claim.

## Acceptance

1. **Statements.** Take the dictated answer from a real, unedited recording. The Read-back lists Statements, and no Statement adds a detail that the Messages do not contain.
2. **Correct.** A "that's not what I said" correction results in a Correct: the validity interval does not change and no closed Fact is added.
3. **No characterisation.** Across 10 recorded Onboarding Sessions, the assistant states no characterisation of the user as fact. A person checks this.
4. **Length.** After the must-haves are covered, the assistant suggests stopping within 2 replies.
5. **Honest opening.** Each limitation in the opening Message is checked against the claims in the threat model at build time.

## Not in Onboarding

- UI guidance: a tour, highlights, starter prompts (PER-38).
- Choosing the opening Message by browser locale, and translations (PER-40).
- Running Onboarding again.
