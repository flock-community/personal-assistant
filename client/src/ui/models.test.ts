import { describe, expect, it } from "vitest";
import { BackendRejected, Unreachable, type DownloadableModel, type DownloadableModels } from "../capture/port";
import { downloadLine, modelProblem } from "./models";

describe("modelProblem", () => {
  it("claims no more than that nothing answered", () => {
    expect(modelProblem(new Unreachable())).toBe("No answer from the backend or the model server.");
    expect(modelProblem(new BackendRejected("models-unavailable"))).toBe("The model server did not answer.");
  });

  it("names the way out when the model server serves only the model it started with", () => {
    expect(modelProblem(new BackendRejected("model-fixed"))).toMatch(/make forget-model/);
  });

  it("says a model is not served", () => {
    expect(modelProblem(new BackendRejected("model-not-served"))).toBe("The model server does not serve that model.");
  });

  it("passes any other rejection through", () => {
    expect(modelProblem(new BackendRejected("unexpected-response", "404"))).toBe("The backend rejected the request: 404");
  });

  it("rethrows an error that is not the backend's", () => {
    expect(() => modelProblem(new TypeError("bug"))).toThrow(TypeError);
  });
});

describe("downloadLine", () => {
  const model = (onDisk: DownloadableModel["onDisk"]): DownloadableModel => ({ name: "gemma", size: "16.9 GB", note: "", fits: "", onDisk });
  const list = (download?: DownloadableModels["download"]): DownloadableModels => ({ models: [], download, login: { state: "LOGGED_OUT" } });

  it("says how far the download is, and that it starts before the size is known", () => {
    const running = { model: "gemma", doneBytes: 4_225_000_000, totalBytes: 16_900_000_000 };
    expect(downloadLine(model("PARTIAL"), list(running))).toBe("Downloading: 25% of 16.9 GB");
    expect(downloadLine(model("ABSENT"), list({ ...running, totalBytes: 0 }))).toBe("Starting…");
    expect(downloadLine(model("PARTIAL"), list({ ...running, problem: "curl failed" }))).toMatch(/partly downloaded/);
  });

  it("asks for a start of the model server only while it does not serve a model on disk", () => {
    expect(downloadLine(model("READY"), list())).toMatch(/Restart the model server/);
    expect(downloadLine(model("READY"), list(), { available: ["gemma"] })).toBe("On disk");
  });
});
