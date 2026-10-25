import { BackendRejected, Unreachable } from "../capture/port";

/**
 * What the model switcher says when listing or switching failed (ADR 0023). The transport reads a 5xx as
 * Unreachable, so a model server that did not answer and a backend that did not are one case here.
 */
export function modelProblem(error: unknown): string {
  if (error instanceof Unreachable) return "No answer from the backend or the model server.";
  if (error instanceof BackendRejected) {
    switch (error.code) {
      case "model-not-served":
        return "The model server does not serve that model.";
      case "model-fixed":
        return "The model server serves only the model it started with. Pick another with make forget-model and make serve.";
      default:
        return `The backend rejected the request: ${error.message}`;
    }
  }
  throw error;
}
