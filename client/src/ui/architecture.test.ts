import { describe, expect, it } from "vitest";
import { EDGES, IDLE, LINGER_MS, NODES, SAMPLE_TURN, STEPS, apply, formatMs, lit, prune, sampleEvents, type StepEvent } from "./architecture";

const start = (id: number, name: string): StepEvent => ({ kind: "start", id, name, at: 0, keys: {} });
const stop = (id: number, name: string, tookMs = 5, error?: string): StepEvent => ({ kind: "stop", id, name, at: 0, keys: {}, tookMs, error });

describe("the live architecture", () => {
  it("lights the arrow and both icons of a step while it runs", () => {
    const { edges, nodes } = lit(apply(IDLE, start(1, "model.reply"), 0));

    expect([...edges]).toEqual([["model", "hot"]]);
    expect([...nodes].sort()).toEqual(["core", "model"]);
  });

  it("keeps an ended step lit for the linger, then lets it go", () => {
    const ended = apply(apply(IDLE, start(1, "recall"), 0), stop(1, "recall"), 1_000);

    expect(lit(prune(ended, 1_000 + LINGER_MS - 1)).edges.get("store")).toBe("hot");
    expect(lit(prune(ended, 1_000 + LINGER_MS)).edges.size).toBe(0);
  });

  it("shows a failed step as failed while it lingers, unless another step still runs on the arrow", () => {
    const failed = apply(apply(IDLE, start(1, "model.extract"), 0), stop(1, "model.extract", 9, "UnparseableExtraction"), 0);

    expect(lit(failed).edges.get("model")).toBe("failed");
    expect(lit(apply(failed, start(2, "model.reply"), 0)).edges.get("model")).toBe("hot");
    expect(failed.last).toEqual({ name: "model.extract", tookMs: 9, error: "UnparseableExtraction" });
  });

  it("lights nothing for a stop whose start came before the stream connected", () => {
    const state = apply(IDLE, stop(7, "facts.write"), 0);

    expect(lit(state).edges.size).toBe(0);
    expect(state.last?.name).toBe("facts.write");
  });

  it("forgets the steps under way when the stream says hello again", () => {
    expect(apply(apply(IDLE, start(1, "turn"), 0), { kind: "hello", at: 0 }, 0)).toEqual(IDLE);
  });

  it("returns the same state from a prune that drops nothing, so nothing renders again", () => {
    const state = apply(IDLE, start(1, "turn"), 0);

    expect(prune(state, 10)).toBe(state);
  });

  it("draws every arrow between icons it knows, and lights only arrows and icons it draws", () => {
    const nodes = new Set(NODES.map((node) => node.id));
    const edges = new Set(EDGES.map((edge) => edge.id));

    EDGES.forEach((edge) => expect(nodes.has(edge.from) && nodes.has(edge.to)).toBe(true));
    Object.values(STEPS).forEach((spec) => {
      spec.edges.forEach((edge) => expect(edges.has(edge)).toBe(true));
      spec.nodes.forEach((node) => expect(nodes.has(node)).toBe(true));
    });
  });

  it("plays a sample turn of known steps, each start before its stop", () => {
    const events = sampleEvents(1_000);

    expect(events).toHaveLength(SAMPLE_TURN.length * 2);
    SAMPLE_TURN.forEach(([, , name]) => expect(STEPS[name]).toBeDefined());
    events.forEach(({ event }, index) => {
      if (event.kind === "stop") expect(events.findIndex(({ event: other }) => other.kind === "start" && other.id === event.id)).toBeLessThan(index);
    });
  });

  it("formats a duration in milliseconds or seconds", () => {
    expect(formatMs(7.4)).toBe("7 ms");
    expect(formatMs(2_600)).toBe("2.6 s");
    expect(formatMs(12_400)).toBe("12 s");
  });
});
