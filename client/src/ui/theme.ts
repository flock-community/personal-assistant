/**
 * The theme preference. A UI setting on this device, not data about the
 * user: it lives in localStorage, outside Recall. index.html repeats the
 * resolve step inline so the theme applies before first paint.
 *
 * Every theme is the same HUD; a theme only swaps colour tokens. Gilded, the
 * light one, also swaps the surfaces.
 * Amber (approval) and red (danger) keep their meaning in every theme.
 */

export const THEMES = ["jarvis", "gilded", "catppuccin-mocha", "charcoal"] as const;

export type Theme = (typeof THEMES)[number];

export const THEME_LABELS: Record<Theme, string> = {
  jarvis: "Jarvis",
  gilded: "Gilded",
  "catppuccin-mocha": "Catppuccin Mocha",
  charcoal: "Charcoal",
};

const STORAGE_KEY = "theme";

/** An unknown or missing value gives the default, Jarvis. Themes of earlier builds are unknown values. */
export function resolveTheme(stored: string | null | undefined): Theme {
  return THEMES.find((theme) => theme === stored) ?? "jarvis";
}

// Storage throws in some private windows. The theme then falls back to the
// default and the choice lasts only until reload.
export function loadTheme(): Theme {
  try {
    return resolveTheme(localStorage.getItem(STORAGE_KEY));
  } catch {
    return "jarvis";
  }
}

export function saveTheme(theme: Theme) {
  try {
    localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    // See loadTheme.
  }
}

type TauriWindow = { __TAURI__?: { core?: { invoke?: (command: string, args: object) => Promise<unknown> } } };

/**
 * Tells the desktop app the theme, so its status view (the quit question, a restart) shows in the same colours. That
 * view has its own origin and storage, so it cannot read the theme itself. Outside the desktop app there is no
 * `__TAURI__` and this does nothing.
 */
export function tellDesktop(theme: Theme, target: TauriWindow = window as TauriWindow) {
  target.__TAURI__?.core?.invoke?.("set_theme", { theme }).catch(() => {});
}
