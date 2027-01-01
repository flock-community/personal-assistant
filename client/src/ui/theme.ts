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

/** The `--color-*` tokens the desktop app's status view draws with (desktop/ui/index.html). */
const DESKTOP_COLORS = [
  "page",
  "panel",
  "ink",
  "muted",
  "line",
  "accent",
  "core",
  "warn",
  "danger",
  "light",
  "reactor",
  "reactor-sheen",
  "reactor-shade",
] as const;

/** The colours the page shows now, for the status view. */
export interface DesktopLook {
  scheme: "light" | "dark";
  colors: Record<string, string>;
}

export function desktopLook(style: CSSStyleDeclaration = getComputedStyle(document.documentElement)): DesktopLook {
  const colors: DesktopLook["colors"] = {};
  for (const name of DESKTOP_COLORS) {
    const color = style.getPropertyValue(`--color-${name}`).trim();
    if (color) colors[name] = color;
  }
  return { scheme: style.colorScheme === "light" ? "light" : "dark", colors };
}

/**
 * Tells the desktop app the theme, so its status view (the quit question, a restart) shows in the same colours. That
 * view has its own origin and storage, so it cannot read the theme itself. The colours go along with the name: Update
 * rebuilds the client and not the app (ADR 0029), so the app may not know a theme the client has. Call it once the
 * theme is on the page. Outside the desktop app there is no `__TAURI__` and this does nothing.
 */
export function tellDesktop(theme: Theme, look: DesktopLook, target: TauriWindow = window as TauriWindow) {
  target.__TAURI__?.core?.invoke?.("set_theme", { theme, look }).catch(() => {});
}
