import { describe, expect, it } from "vitest";
import { featureMenu } from "./featureMenu";
import { rounds } from "./scheduled.fixture";

describe("featureMenu", () => {
  it("lists the row of a Feature that is on", () => {
    expect(featureMenu([rounds()])).toEqual([{ view: "scheduled", label: "Scheduled tasks", icon: "alarm" }]);
  });

  it("leaves out the rows of a Feature that is off or waits for another", () => {
    expect(featureMenu([rounds({ on: false })])).toEqual([]);
    expect(featureMenu([rounds({ waitingFor: ["Gmail"] })])).toEqual([]);
  });

  it("leaves out a row whose view or icon the client does not carry", () => {
    const menu = [
      { view: "reminders", label: "Reminders", icon: "alarm" },
      { view: "scheduled", label: "Scheduled tasks", icon: "rocket" },
    ];
    expect(featureMenu([rounds({ menu })])).toEqual([]);
  });
});
