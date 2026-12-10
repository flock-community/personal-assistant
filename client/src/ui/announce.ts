import { createContext, useContext } from "react";

/** Says a short text in the app's one status region (App), as "Copied" after a copy. */
export const Announce = createContext<(text: string) => void>(() => {});

export function useAnnounce(): (text: string) => void {
  return useContext(Announce);
}
