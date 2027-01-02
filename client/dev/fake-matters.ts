import type { Matter, MatterAnswer, MatterList, MatterMessageRequest, MatterOption, MatterSweep } from "../src/generated/model/index.ts";

/** Throwaway decisions of the chief of staff for the fake backend (ADR 0102), kept in memory. An act only says what it
 * would do: the fake Tasks do not change. */
export interface MatterData {
  matters: Matter[];
  last?: MatterSweep;
}

const day = (now: Date, days: number) => new Date(now.getTime() + days * 86_400_000).toISOString().slice(0, 10);

const option = (label: string, consequence: string, act: MatterOption["act"] = "NONE", days = 0): MatterOption => ({
  label,
  consequence,
  act,
  days,
});

export function createMatterData(now: Date): MatterData {
  const matter = (id: string, title: string, extra: Partial<Matter>): Matter => ({
    id,
    title,
    context: "",
    sources: [],
    waitingFor: undefined,
    options: [],
    recommended: undefined,
    reason: "",
    due: undefined,
    state: "OPEN",
    openedAt: now.toISOString(),
    closedAt: undefined,
    answerOption: undefined,
    answerText: undefined,
    answerMessage: undefined,
    outcome: undefined,
    ...extra,
  });
  return {
    matters: [
      matter("d1", "Accept the painter's quote?", {
        context: "The painter asks 2,400 euro for the hall and can start on the 18th. The quote ends this week.",
        sources: [
          { kind: "TASK", label: "Answer the painter", target: "1" },
          { kind: "NOTE", label: "House/Painter.md", target: "House/Painter.md" },
        ],
        options: [
          option("Accept it", "The work starts on the 18th.", "COMPLETE_TASK"),
          option("Ask a second quote first", "It costs about two weeks and this quote ends.", "POSTPONE_TASK", 14),
        ],
        recommended: 0,
        reason: "The price is within the budget in your note.",
        due: day(now, 0),
      }),
      matter("d2", "Which school do you register for?", {
        context: "Both schools close their registration in two weeks. The task has not changed for 16 days.",
        sources: [{ kind: "TASK", label: "Register for a school", target: "2" }],
        options: [
          option("The Linden school", "It is closest to home."),
          option("The Harbour school", "It has room for after-school care."),
        ],
        due: day(now, 13),
      }),
      matter("d3", "Remind the notary about the deed?", {
        context: "The notary promised the draft on Monday.",
        sources: [{ kind: "EVENT", label: "Sign at the notary", target: undefined }],
        waitingFor: "The notary",
        options: [
          option("Ask the notary for the draft", "You hear today where it stands.", "WRITE_MESSAGE"),
          option("Visit the notary", "You see the draft before you sign.", "PLAN_EVENT"),
          option("Wait until Thursday", "The appointment still fits."),
        ],
        recommended: 0,
        reason: "The appointment is this week.",
      }),
    ],
    last: { at: now.toISOString(), outcome: "raised", read: 9, raised: 3 },
  };
}

const OUTCOMES: Record<MatterOption["act"], string> = {
  NONE: "Noted in the task.",
  CREATE_TASK: "Added the task.",
  COMPLETE_TASK: "Marked the task as done.",
  POSTPONE_TASK: "Moved the task.",
  WRITE_MESSAGE: "Added the task. The message is in it. Nothing was sent.",
  PLAN_EVENT: "Put it in your calendar.",
};

export function answerMatters(data: MatterData, on: boolean, method: string, url: string, body: unknown): { status: number; body: unknown } {
  if (url === "/matters" && method === "GET") {
    const open = data.matters.filter((each) => each.state === "OPEN");
    const closed = data.matters
      .filter((each) => each.state !== "OPEN")
      .sort((a, b) => b.closedAt!.localeCompare(a.closedAt!));
    return { status: 200, body: { on, matters: [...open, ...closed], last: data.last } satisfies MatterList };
  }
  if (url === "/matters/sweep") {
    data.last = { at: new Date().toISOString(), outcome: "unchanged", read: 0, raised: 0 };
    return { status: 200, body: { ran: true, sweep: data.last, skipped: undefined } };
  }
  const [, id, part] = /^\/matters\/([^/]+)\/(answer|message|dismiss|reopen)$/.exec(url) ?? [];
  const matter = data.matters.find((each) => each.id === id);
  if (!matter) return { status: 404, body: { code: "matter-not-found", description: undefined } };
  if (matter.state !== (part === "reopen" ? "DISMISSED" : "OPEN"))
    return { status: 409, body: { code: "matter-closed", description: undefined } };
  if (part === "message") {
    const { text } = body as MatterMessageRequest;
    return { status: 200, body: { text: `Hello,\n\nCould you send me the draft of the deed?${text ? ` ${text}` : ""}\n\nThank you` } };
  }
  if (part === "reopen") Object.assign(matter, { state: "OPEN", closedAt: undefined, outcome: undefined });
  else if (part === "dismiss")
    Object.assign(matter, { state: "DISMISSED", closedAt: new Date().toISOString(), outcome: "No decision needed." });
  else {
    const answer = body as MatterAnswer;
    // The word "refuse" shows how a refused answer looks.
    if (answer.text === "refuse")
      return { status: 409, body: { code: "matter-refused", description: "The task did not change: its project is archived." } };
    const act = answer.option == null ? "NONE" : matter.options[answer.option]!.act;
    Object.assign(matter, {
      state: "ANSWERED",
      closedAt: new Date().toISOString(),
      answerOption: answer.option,
      answerText: answer.text,
      answerMessage: answer.message,
      outcome: OUTCOMES[act],
    });
  }
  return { status: 200, body: matter };
}
