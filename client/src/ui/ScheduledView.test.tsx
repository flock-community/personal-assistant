import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { OptionalFeature } from "./FeatureOff";
import { ScheduledView } from "./ScheduledView";
import { rounds } from "./scheduled.fixture";

const never = () => new Promise<never>(() => {});

function render(feature: OptionalFeature): string {
  return renderToStaticMarkup(
    <ScheduledView
      feature={feature}
      onRetry={never}
      onSave={never}
      onAction={never}
      onTurnOn={never}
      onOpenFeature={() => {}}
    />,
  );
}

describe("the Scheduled tasks view", () => {
  it("shows the tasks, the built-ins and the quiet hours while the Feature is on, with the way to its page", () => {
    const html = render({ read: true, view: rounds() });

    expect(html).toContain("Your tasks");
    expect(html).toContain("Built in");
    expect(html).toContain("School mail");
    expect(html).toContain("Open in Features");
    expect(html).not.toContain("are off");
  });

  it("says so at its address while the Feature is off, and offers to turn it on", () => {
    const html = render({ read: true, view: rounds({ on: false, summary: "Runs the tasks you give it." }) });

    expect(html).toContain("Scheduled tasks are off");
    expect(html).toContain("Runs the tasks you give it. Turn it on, and it joins the menu.");
    expect(html).toMatch(/<button type="button" class="hud-button hud-button-primary">Turn on<\/button>/);
    expect(html).toContain("Open in Features");
    expect(html).not.toContain("Your tasks");
  });

  it("sends the user to the Features page to turn on one that first asks to confirm what it reaches", () => {
    const html = render({ read: true, view: rounds({ on: false, crosses: true, confirmed: false }) });

    expect(html).not.toContain("Turn on</button>");
    expect(html).toMatch(/class="hud-button hud-button-primary">Open in Features<\/button>/);
  });

  it("says why it cannot be turned on yet", () => {
    const html = render({ read: true, view: rounds({ on: false, waitingFor: ["Ollama"] }) });

    expect(html).toContain("Needs Ollama on.");
    expect(html).toMatch(/<button type="button" disabled="" class="hud-button hud-button-primary">Turn on<\/button>/);
  });

  it("loads, fails with Retry, and says when the build has no such Feature", () => {
    expect(render({ read: false })).toContain("Loading the scheduled tasks.");
    expect(render({ read: false, error: "Couldn't read the Features. The backend is unreachable." })).toMatch(
      /Read failed.*backend is unreachable.*Retry/s,
    );
    expect(render({ read: true })).toContain("This build of the assistant has no scheduled tasks.");
  });
});
