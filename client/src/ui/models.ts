import { BackendRejected, Unreachable, type DownloadableModel, type DownloadableModels, type ModelList } from "../capture/port";
import { size } from "./transcription";

/**
 * What the model switcher says when listing or switching failed (ADR 0024). A 503 without a Problem is Unreachable and
 * can come from either server; models-unavailable is the backend saying that the model server did not answer.
 */
export function modelProblem(error: unknown): string {
  if (error instanceof Unreachable) return "No answer from the backend or the model server.";
  if (error instanceof BackendRejected) {
    switch (error.code) {
      case "models-unavailable":
        return "The model server did not answer.";
      case "model-not-served":
        return "The model server does not serve that model.";
      case "model-fixed":
        return "The model server serves only the model it started with. Pick another with make forget-model and make serve.";
      case "download-running":
        return "Another model is being downloaded. Wait until it is done.";
      case "model-on-disk":
        return "That model is already on disk.";
      default:
        return `The backend rejected the request: ${error.message}`;
    }
  }
  throw error;
}

export function downloading(list?: DownloadableModels): boolean {
  return list?.download !== undefined && list.download.problem === undefined;
}

/** What the row of a model says under its name (ADR 0092). */
export function downloadLine(model: DownloadableModel, list: DownloadableModels, served?: ModelList): string {
  const { download } = list;
  if (download?.model === model.name && download.problem === undefined) {
    if (download.totalBytes === 0) return "Starting…";
    const percent = Math.floor((download.doneBytes / download.totalBytes) * 100);
    return `Downloading: ${percent}% of ${size(download.totalBytes)}`;
  }
  if (served?.available.includes(model.name)) return "On disk";
  switch (model.onDisk) {
    case "READY":
      return "On disk. Restart the model server to use it.";
    case "UNMANAGED":
      return `Not finished. Run make fetch MODEL=${model.name}.`;
    case "PARTIAL":
      return `${model.size}, partly downloaded`;
    case "ABSENT":
      return model.size;
  }
}
