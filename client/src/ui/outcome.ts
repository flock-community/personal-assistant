import { BackendRejected, Unreachable } from "../capture/port";

export type Outcome<T> = { ok: true; value: T } | { ok: false; problem: string; code?: string };

export function outcomeOf(onUnreachable: () => void) {
  return async function call<T>(
    work: () => Promise<T>,
    words: string,
    mapRejected?: (e: BackendRejected) => string,
  ): Promise<Outcome<T>> {
    try {
      return { ok: true, value: await work() };
    } catch (error) {
      if (error instanceof Unreachable) {
        onUnreachable();
        return { ok: false, problem: words };
      }
      if (error instanceof BackendRejected)
        return { ok: false, problem: mapRejected ? mapRejected(error) : error.message, code: error.code };
      throw error;
    }
  };
}
