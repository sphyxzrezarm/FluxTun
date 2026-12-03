import type { Theme } from "../types";

/** localStorage mirrors the theme so it survives restarts even before config.json is read. */
const STORAGE_KEY = "fluxtun.theme";

export function readStoredTheme(): Theme | null {
  try {
    const value = window.localStorage.getItem(STORAGE_KEY);
    return value === "dark" || value === "light" || value === "monochrome" ? value : null;
  } catch {
    return null;
  }
}

export function writeStoredTheme(theme: Theme): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, theme);
  } catch {
    /* storage may be unavailable; config.json still keeps the choice */
  }
}
