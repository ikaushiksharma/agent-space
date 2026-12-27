// Light or dark. macOS tells the whole window, so every colour simply follows `prefers-color-scheme`.
import { setTheme } from "@tauri-apps/api/app";

export const appearances = ["auto", "light", "dark"] as const;
export type Appearance = (typeof appearances)[number];

const KEY = "appearance";

export const night = matchMedia("(prefers-color-scheme: dark)");

export const savedAppearance = () => appearances.find((name) => name === localStorage.getItem(KEY)) ?? "auto";

/** "auto" follows the Mac's own setting. */
export function applyAppearance(appearance: Appearance) {
  localStorage.setItem(KEY, appearance);
  return setTheme(appearance === "auto" ? null : appearance);
}
