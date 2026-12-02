import { SUPPORT_CONFIG } from "../config/support";
import { isTauri } from "./tauri";

export { SUPPORT_CONFIG };

export async function openSupportLink(url: string) {
  if (isTauri()) {
    const { open } = await import("@tauri-apps/plugin-shell");
    await open(url);
    return;
  }
  window.open(url, "_blank", "noopener,noreferrer");
}