// Keeps the window above others, on every desktop.
import { invoke } from "@tauri-apps/api/core";

const KEY = "on-top";

export const isOnTopSaved = () => localStorage.getItem(KEY) === "yes";

export function keepOnTop(isOnTop: boolean) {
  localStorage.setItem(KEY, isOnTop ? "yes" : "no");
  return invoke<void>("keep_on_top", { on: isOnTop });
}
