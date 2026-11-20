import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { FailedReply } from "./FailedReply";

const unused = async () => {};

describe("FailedReply", () => {
  it("says the model cannot read the attached image and how to make it", () => {
    const html = renderToStaticMarkup(<FailedReply failure="MEDIA_UNSUPPORTED" onRetry={unused} onSwitchAndRetry={unused} />);

    expect(html).toContain("The model cannot read the attached image or video.");
    expect(html).toContain("vision projector (mmproj)");
    expect(html).toContain("Retry");
  });

  it("tells nothing more for another failure", () => {
    const html = renderToStaticMarkup(<FailedReply failure="OTHER" onRetry={unused} onSwitchAndRetry={unused} />);

    expect(html).toContain("The reply failed before it was stored.");
    expect(html).not.toContain("mmproj");
  });
});
