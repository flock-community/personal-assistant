import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { SegmentedTabs, tabId } from "./SegmentedTabs";

describe("SegmentedTabs", () => {
  it("gives every tab a stable id and points every tab at the panel, which the selected tab's id labels", () => {
    const html = renderToStaticMarkup(
      <SegmentedTabs
        label="Show"
        idPrefix="tasks"
        panelId="tasks-tab-panel"
        tabs={[
          { id: "projects", label: "Projects" },
          { id: "all", label: "All tasks" },
        ]}
        selected="all"
        onSelect={() => undefined}
      />,
    );

    expect(html).toContain('id="tasks-tab-projects"');
    expect(html).toContain('id="tasks-tab-all"');
    expect(html.match(/aria-controls="tasks-tab-panel"/g)).toHaveLength(2);
    expect(tabId("tasks", "all")).toBe("tasks-tab-all");
  });

  it("makes an id without spaces of a folder query", () => {
    expect(tabId("mail-folder", "label:Big Project")).toBe("mail-folder-tab-label%3ABig%20Project");
  });
});
