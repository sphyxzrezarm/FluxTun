import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type Lang = "en" | "ru";
export type Phase = "stop" | "proxy" | "shortcuts" | "folder" | "data" | "done";

export async function revealWindow() {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const window = getCurrentWindow();
  await window.show();
  await window.setFocus();
}

export async function loadLocale(): Promise<Lang> {
  if (!inTauri) return "en";
  const value = await invoke<string>("locale");
  return value === "ru" ? "ru" : "en";
}

export async function runUninstall(wipe: boolean, onPhase: (phase: Phase) => void) {
  if (!inTauri) {
    const phases: Phase[] = wipe
      ? ["stop", "proxy", "shortcuts", "folder", "data", "done"]
      : ["stop", "proxy", "shortcuts", "folder", "done"];
    for (const phase of phases) {
      onPhase(phase);
      await new Promise((resolve) => setTimeout(resolve, 450));
    }
    return;
  }
  const unlisten = await listen<Phase>("uninstall-progress", (event) => onPhase(event.payload));
  try {
    await invoke("uninstall", { wipe });
    onPhase("done");
  } finally {
    unlisten();
  }
}

export async function cancelUninstall() {
  if (!inTauri) return;
  await invoke("cancel");
}

export async function minimizeWindow() {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().minimize();
}

export async function closeUninstall() {
  if (!inTauri) return;
  await invoke("close_window");
}
