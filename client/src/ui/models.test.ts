import { describe, expect, it } from "vitest";
import { BackendRejected, Unreachable } from "../capture/port";
import { modelProblem } from "./models";

describe("modelProblem", () => {
  it("claims no more than that nothing answered", () => {
    expect(modelProblem(new Unreachable())).toBe("No answer from the backend or the model server.");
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
