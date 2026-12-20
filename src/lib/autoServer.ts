import { displayName, formatPing } from "./format";
import type { Language, ServerView, Subscription } from "../types";

export const AUTO_SERVER_ID = "auto";

export function isAutoServerId(id: string | null | undefined): boolean {
  return id === AUTO_SERVER_ID;
}

export function playableServers(servers: ServerView[]): ServerView[] {
  return servers.filter((server) => !server.info && !server.isDivider && !isAutoStub(server));
}

export function autoServerAvailable(subscriptions: Subscription[], servers: ServerView[]): boolean {
  if (subscriptions.length > 0) return true;
  return playableServers(servers).filter((server) => !server.subscriptionId).length >= 5;
}

export function bestAutoServer(servers: ServerView[], skipId?: string | null): ServerView | null {
  const ranked = playableServers(servers)
    .filter((server) => server.id !== skipId && server.pingMs != null && server.pingMs > 0)
    .sort((left, right) => (left.pingMs ?? 0) - (right.pingMs ?? 0));
  return ranked[0] ?? null;
}

export function autoServerNode(
  servers: ServerView[],
  activeId: string | null | undefined,
  connected: boolean,
): ServerView | null {
  return (connected && activeId ? servers.find((server) => server.id === activeId) : null) ?? bestAutoServer(servers);
}

export function autoServerCaption(
  lang: Language,
  servers: ServerView[],
  activeId: string | null | undefined,
  connected: boolean,
): string {
  const node = autoServerNode(servers, activeId, connected);
  const title = lang === "en" ? "Auto Server" : "Автовыбор";
  if (!node) return title;
  const ping = node.pingMs != null && node.pingMs > 0 ? ` (${formatPing(node.pingMs)})` : "";
  return `${title} · ${displayName(node.name)}${ping}`;
}

export function autoServerDetail(
  servers: ServerView[],
  activeId: string | null | undefined,
  connected: boolean,
): string {
  const node = autoServerNode(servers, activeId, connected);
  if (!node) return "";
  const ping = node.pingMs != null && node.pingMs > 0 ? ` (${formatPing(node.pingMs)})` : "";
  return `${displayName(node.name)}${ping}`;
}

function isAutoStub(server: ServerView): boolean {
  const name = displayName(server.name).trim();
  const raw = server.name.trim();
  const blob = `${raw} ${name}`;
  if (/[⬇↓⤵️👇]/.test(blob)) return true;
  if (/^⚠/.test(name) || /^⚠/.test(raw)) return true;
  if (/резервн\w*\s+сервер/i.test(blob) || /reserve\s+servers?/i.test(blob)) return true;
  const letters = blob.replace(/[^\p{L}\p{N}]/gu, "");
  return letters.length < 2;
}
