import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export type InstallRequest = {
  path: string;
  desktop: boolean;
  startMenu: boolean;
  autostart: boolean;
  language: string;
  theme: string;
  accent: string;
  mode: string;
};

export type Phase = "unpack" | "settings" | "shortcuts" | "done" | "error";

export async function revealWindow() {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const window = getCurrentWindow();
  await window.show();
  await window.setFocus();
}

export async function closeWindow() {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().close();
}

export async function minimizeWindow() {
  if (!inTauri) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  await getCurrentWindow().minimize();
}

export async function diskFree(path: string): Promise<{ drive: string; freeBytes: number } | null> {
  if (!inTauri) {
    const drive = path.trim().slice(0, 2) || "C:";
    return { drive, freeBytes: 128_849_018_880 };
  }
  try {
    return await invoke("disk_free", { path });
  } catch {
    return null;
  }
}

export async function browseFolder(current: string): Promise<string | null> {
  if (!inTauri) return current;
  return invoke("browse_folder", { current });
}

export async function runInstall(request: InstallRequest, onPhase: (phase: Phase, message?: string) => void) {
  if (!inTauri) {
    for (const phase of ["unpack", "settings", "shortcuts", "done"] as const) {
      onPhase(phase);
      await new Promise((resolve) => setTimeout(resolve, 650));
    }
    return;
  }
  const unlisten = await listen<{ phase: Phase }>("install-progress", (event) => {
    onPhase(event.payload.phase);
  });
  try {
    await invoke("install", { request });
    onPhase("done");
  } catch (error) {
    onPhase("error", error instanceof Error ? error.message : String(error));
    throw error;
  } finally {
    unlisten();
  }
}

export type ExistingInstall = {
  installPath: string;
  installedVersion: string;
};

export async function checkExisting(): Promise<ExistingInstall | null> {
  if (!inTauri) return null;
  return invoke("check_existing_installation");
}

export async function runUpdate(installPath: string, onPhase: (phase: Phase, message?: string) => void) {
  if (!inTauri) {
    for (const phase of ["unpack", "shortcuts", "done"] as const) {
      onPhase(phase);
      await new Promise((resolve) => setTimeout(resolve, 450));
    }
    return;
  }
  const unlisten = await listen<{ phase: Phase }>("install-progress", (event) => {
    onPhase(event.payload.phase);
  });
  try {
    await invoke("update_existing", { installPath });
    onPhase("done");
  } catch (error) {
    onPhase("error", error instanceof Error ? error.message : String(error));
    throw error;
  } finally {
    unlisten();
  }
}

export async function launchApp() {
  if (!inTauri) return;
  await invoke("launch");
}

export async function finishSetup() {
  if (!inTauri) return;
  await invoke("finish");
}
