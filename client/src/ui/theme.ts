/**
 * The theme preference. A UI setting on this device, not data about the
 * user: it lives in localStorage, outside Recall. index.html repeats the
 * resolve step inline so the theme applies before first paint.
 */

export const THEMES = ["mykonos", "terminal-mocha", "terminal-latte"] as const;

export type Theme = (typeof THEMES)[number];

export type ThemeFamily = "mykonos" | "terminal";

export const THEME_LABELS: Record<Theme, string> = {
  mykonos: "Mykonos",
  "terminal-mocha": "Terminal Mocha",
  "terminal-latte": "Terminal Latte",
};

const STORAGE_KEY = "theme";

/** An unknown or missing value gives the default, Mykonos. */
export function resolveTheme(stored: string | null | undefined): Theme {
  return THEMES.find((theme) => theme === stored) ?? "mykonos";
}

/** The two looks. Markup differs per family; the flavour is tokens only. */
export function themeFamily(theme: Theme): ThemeFamily {
  return theme === "mykonos" ? "mykonos" : "terminal";
}

// Storage throws in some private windows. The theme then falls back to the
// default and the choice lasts only until reload.
export function loadTheme(): Theme {
  try {
    return resolveTheme(localStorage.getItem(STORAGE_KEY));
  } catch {
    return "mykonos";
  }
}

export function saveTheme(theme: Theme) {
  try {
    localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    // See loadTheme.
  }
}
