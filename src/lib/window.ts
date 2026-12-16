import { markWindowHidden } from "./presence";
import { isTauri } from "./tauri";

export async function windowAction(kind: "minimize" | "close") {
  if (!isTauri()) return;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const window = getCurrentWindow();
  if (kind === "minimize") {
    markWindowHidden(true);
    await window.minimize();
  } else await window.close();
}
