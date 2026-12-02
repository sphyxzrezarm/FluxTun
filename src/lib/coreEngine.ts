import type { ConnectionView, Language } from "../types";
import { t } from "./i18n";

export function activeCoreEngine(connection: ConnectionView): "sing-box" | "xray" | null {
  if (connection.status !== "connected" && connection.status !== "connecting") return null;
  const raw = connection.activeCoreEngine?.trim().toLowerCase();
  if (raw === "xray") return "xray";
  if (raw === "sing-box") return "sing-box";
  return null;
}

export function coreEngineBadgeLabel(lang: Language, engine: "sing-box" | "xray"): string {
  return engine === "xray" ? t(lang, "coreBadgeXray") : t(lang, "coreBadgeSingBox");
}