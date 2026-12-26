import { BackendRejected, Unreachable, type DownloadableModel, type DownloadableModels, type ModelList } from "../capture/port";
import { size } from "./transcription";

/**
 * What the model switcher says when listing or switching failed (ADR 0024). The transport reads a 5xx as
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
    if (download.totalBytes === 0) return "Starting the download.";
    const percent = Math.floor((download.doneBytes / download.totalBytes) * 100);
    return `Downloading: ${percent}% (${size(download.doneBytes)} of ${size(download.totalBytes)}).`;
  }
  if (served?.available.includes(model.name)) return "On disk, and in the list above.";
  switch (model.onDisk) {
    case "READY":
      return "On disk. Start the model server again to use it.";
    case "UNMANAGED":
      return `Its folder is there, and the download was not finished. Finish it with make fetch MODEL=${model.name}.`;
    case "PARTIAL":
      return `${model.size}. A part of it is here, and the download goes on from there.`;
    case "ABSENT":
      return model.size;
  }
}
