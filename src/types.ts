export type Mode = "system" | "tun";
export type Theme = "dark" | "light" | "monochrome";
export type Accent = "violet" | "cyan" | "mint" | "rose" | "amber";
export type Language = "ru" | "en";
export type Tab = "home" | "servers" | "routing" | "logs" | "settings";
export type ConnectionStatus = "disconnected" | "connecting" | "connected" | "error";

export interface Settings {
  mode: Mode;
  theme: Theme;
  accent: Accent;
  language: Language;
  autostart: boolean;
  autoConnect: boolean;
  closeToTray: boolean;
  selectedServerId: string | null;
  bypassRu: boolean;
  directExceptions: string;
  directApps: string;
  proxyApps: string;
  tlsFragment: boolean;
  multiplex: boolean;
  ipStrategy: "auto" | "ipv4" | "ipv6" | "ipv4_only";
  mixedPort: number;
  subscriptionUserAgent: "auto" | "chrome" | "edge" | "firefox" | "fluxtun" | "happ" | "custom";
  subscriptionUserAgentCustom: string;
  pingMethod: "url" | "tcp" | "icmp";
  pingUrl: string;
  subscriptionAutoUpdate: boolean;
  coreEngine: "auto" | "sing-box" | "xray";
  overlayEnabled: boolean;
  overlayHotkey: string;
  hotkeyLocked: boolean;
  deviceHwid: string;
  gameVoiceBooster: boolean;
  autoFailover: boolean;
}

export interface Subscription {
  id: string;
  name: string;
  url: string;
  updatedAt: string;
  announce: string;
  supportUrl: string;
  webPageUrl: string;
  upload: number;
  download: number;
  total: number;
  expire: number;
  renewUrl?: string;
  notices: string[];
  nameOverride?: boolean;
  allowInsecure?: boolean;
}

export interface ServerView {
  id: string;
  name: string;
  protocol: string;
  label: string;
  server: string;
  port: number;
  flag: string;
  subscriptionId: string | null;
  pingMs: number | null;
  raw: string;
  info: boolean;
  isDivider?: boolean;
}

export interface ConnectionView {
  status: ConnectionStatus;
  serverId: string | null;
  connectedAt: number | null;
  error: string | null;
  isAdmin: boolean;
  coreFound: boolean;
  activeCoreEngine?: string;
}

export interface UiState {
  settings: Settings;
  subscriptions: Subscription[];
  servers: ServerView[];
  connection: ConnectionView;
  appVersion: string;
}

export interface ImportResult {
  added: number;
  updated: number;
  skipped: number;
  subscriptionId: string | null;
  name: string;
  empty?: boolean;
}

export interface ImportConfigurationPayload {
  kind: "subscription" | "key" | "json";
  text: string;
  name?: string;
  allowInsecure: boolean;
}

export interface ReleaseChannel {
  version: string;
  isBeta: boolean | null;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  tagName: string;
  body: string;
  downloadUrl: string | null;
  available: boolean;
  prerelease: boolean;
}

export interface UpdateProgress {
  downloaded: number;
  total: number;
}

export interface ConflictingApp {
  name: string;
  processName: string;
}

export interface Traffic {
  up: number;
  down: number;
}

export interface PingResult {
  serverId: string;
  pingMs: number;
}

export interface SettingsPatch {
  theme?: Theme;
  accent?: Accent;
  language?: Language;
  autostart?: boolean;
  autoConnect?: boolean;
  closeToTray?: boolean;
  bypassRu?: boolean;
  directExceptions?: string;
  directApps?: string;
  proxyApps?: string;
  tlsFragment?: boolean;
  multiplex?: boolean;
  ipStrategy?: "auto" | "ipv4" | "ipv6" | "ipv4_only";
  mixedPort?: number;
  subscriptionUserAgent?: "auto" | "chrome" | "edge" | "firefox" | "fluxtun" | "happ" | "custom";
  subscriptionUserAgentCustom?: string;
  pingMethod?: "url" | "tcp" | "icmp";
  pingUrl?: string;
  subscriptionAutoUpdate?: boolean;
  coreEngine?: "auto" | "sing-box" | "xray";
  overlayEnabled?: boolean;
  overlayHotkey?: string;
  hotkeyLocked?: boolean;
  gameVoiceBooster?: boolean;
  autoFailover?: boolean;
}

export interface ExitInfo {
  ip: string;
  country: string;
  code: string;
}

export interface SpeedSample {
  up: number;
  down: number;
}
