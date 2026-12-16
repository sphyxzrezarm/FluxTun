import type { ExitInfo, ImportConfigurationPayload, ImportResult, ReleaseChannel, SettingsPatch, Traffic, UiState, UpdateInfo } from "../types";
import { isTauri } from "./tauri";

type Handler = (payload: unknown) => void;
const bus = new Map<string, Set<Handler>>();

const demo: UiState = {
  settings: {
    mode: "system",
    theme: "dark",
    accent: "violet",
    language: "ru",
    autostart: false,
    autoConnect: false,
    closeToTray: true,
    selectedServerId: "s1",
    bypassRu: true,
    directExceptions: "",
    directApps: "",
    proxyApps: "",
    tlsFragment: false,
    multiplex: false,
    ipStrategy: "auto",
    mixedPort: 0,
    subscriptionUserAgent: "auto",
    subscriptionUserAgentCustom: "",
    pingMethod: "tcp",
    pingUrl: "http://gstatic.com",
    subscriptionAutoUpdate: true,
    coreEngine: "auto",
    overlayEnabled: false,
    overlayHotkey: "Alt+V",
    hotkeyLocked: false,
    deviceHwid: "a1b2c3d4e5f6789012345678abcdef01",
    gameVoiceBooster: true,
  },
  subscriptions: [
    {
      id: "sub",
      name: "EXTRA VPN",
      url: "https://example.com/sub",
      updatedAt: "2026-11-27 12:00 UTC",
      announce: "Добро пожаловать.\nПоддержка: https://t.me/netpulse",
      supportUrl: "https://t.me/netpulse",
      webPageUrl: "https://example.com",
      upload: 0,
      download: 14_200_000_000,
      total: 100_000_000_000,
      expire: Math.floor(Date.UTC(2026, 11, 27) / 1000),
      notices: ["Ваш ID: tg_8194671270_v1"],
    },
  ],
  servers: [
    { id: "s1", name: "🇩🇪 Frankfurt", protocol: "vless", label: "VLESS Reality", server: "de.example.com", port: 443, flag: "🇩🇪", subscriptionId: "sub", pingMs: 42, raw: "vless://11111111-1111-1111-1111-111111111111@de.example.com:443?security=reality&type=tcp#Frankfurt", info: false },
    { id: "s2", name: "🇳🇱 Amsterdam", protocol: "vless", label: "VLESS WS", server: "nl.example.com", port: 443, flag: "🇳🇱", subscriptionId: "sub", pingMs: 78, raw: "vless://22222222-2222-2222-2222-222222222222@nl.example.com:443?type=ws#Amsterdam", info: false },
    { id: "s3", name: "🇺🇸 New York", protocol: "trojan", label: "Trojan", server: "us.example.com", port: 443, flag: "🇺🇸", subscriptionId: "sub", pingMs: 148, raw: "trojan://secret@us.example.com:443#NewYork", info: false },
    { id: "s4", name: "🇯🇵 Tokyo", protocol: "shadowsocks", label: "SS aes-256-gcm", server: "jp.example.com", port: 8388, flag: "🇯🇵", subscriptionId: null, pingMs: 210, raw: "ss://YWVzLTI1Ni1nY206c2VjcmV0@jp.example.com:8388#Tokyo", info: false },
    { id: "s5", name: "🇸🇬 Singapore", protocol: "vmess", label: "VMess WS", server: "sg.example.com", port: 443, flag: "🇸🇬", subscriptionId: "sub", pingMs: null, raw: "vmess://eyJhZGQiOiJzZy5leGFtcGxlLmNvbSJ9", info: false },
  ],
  connection: {
    status: "disconnected",
    serverId: null,
    connectedAt: null,
    error: null,
    isAdmin: false,
    coreFound: true,
    activeCoreEngine: "",
  },
  appVersion: "1.2.2",
};

let mock = structuredClone(demo);
let autopilotPreview = {
  smartAutopilot: true,
  autopilotAutoAdd: false,
  learnedProxyDomains: [] as string[],
};
let logs = [
  "sing-box 1.14.4",
  "INFO mixed inbound started at 127.0.0.1:10808",
  "INFO clash api listening at 127.0.0.1:9090",
];
let trafficTimer = 0;

function emit(name: string, payload: unknown) {
  bus.get(name)?.forEach((handler) => handler(payload));
}

function publish() {
  emit("core-state", structuredClone(mock));
}

async function mockInvoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  switch (command) {
    case "get_state":
      return structuredClone(mock) as T;
    case "get_logs":
      return [...logs] as T;
    case "clear_logs":
      logs = [];
      return undefined as T;
    case "is_admin":
      return false as T;
    case "connect": {
      if (!mock.settings.selectedServerId) throw new Error("no_server");
      mock.connection = {
        ...mock.connection,
        status: "connecting",
        error: null,
        serverId: mock.settings.selectedServerId,
        activeCoreEngine: mock.settings.coreEngine === "xray" ? "xray" : "sing-box",
      };
      publish();
      await delay(700);
      mock.connection = {
        ...mock.connection,
        status: "connected",
        connectedAt: Date.now(),
        error: null,
        activeCoreEngine: mock.settings.coreEngine === "xray" ? "xray" : "sing-box",
      };
      logs = [...logs, "INFO outbound connection established"].slice(-250);
      emit("core-log", logs[logs.length - 1]);
      publish();
      window.clearInterval(trafficTimer);
      trafficTimer = window.setInterval(() => {
        emit("traffic", { up: 40_000 + Math.random() * 180_000, down: 200_000 + Math.random() * 2_400_000 });
      }, 1000);
      return structuredClone(mock) as T;
    }
    case "disconnect":
      window.clearInterval(trafficTimer);
      mock.connection = {
        ...mock.connection,
        status: "disconnected",
        connectedAt: null,
        serverId: null,
        error: null,
        activeCoreEngine: "",
      };
      publish();
      emit("traffic", { up: 0, down: 0 });
      return structuredClone(mock) as T;
    case "set_mode": {
      const mode = String(args?.mode);
      if (mode === "tun") throw new Error("need_admin");
      mock.settings.mode = "system";
      publish();
      return structuredClone(mock) as T;
    }
    case "select_server": {
      mock.settings.selectedServerId = String(args?.id);
      publish();
      if (mock.connection.status === "connected") return mockInvoke("connect");
      return structuredClone(mock) as T;
    }
    case "delete_server":
      mock.servers = mock.servers.filter((server) => server.id !== args?.id);
      if (mock.settings.selectedServerId === args?.id) mock.settings.selectedServerId = null;
      publish();
      return structuredClone(mock) as T;
    case "delete_subscription":
      mock.subscriptions = mock.subscriptions.filter((sub) => sub.id !== args?.id);
      mock.servers = mock.servers.filter((server) => server.subscriptionId !== args?.id);
      publish();
      return structuredClone(mock) as T;
    case "import_clipboard":
    case "import_configuration":
    case "import_text": {
      const id = `s${Date.now()}`;
      mock.servers.push({
        id,
        name: "🇫🇷 Paris",
        protocol: "vless",
        label: "VLESS Reality",
        server: "fr.example.com",
        port: 443,
        flag: "🇫🇷",
        subscriptionId: null,
        pingMs: null,
        raw: "vless://33333333-3333-3333-3333-333333333333@fr.example.com:443?security=reality&type=tcp#Paris",
        info: false,
      });
      if (!mock.settings.selectedServerId) mock.settings.selectedServerId = id;
      publish();
      const customName = String(args?.customName ?? "").trim();
      return { added: 1, updated: 0, skipped: 0, subscriptionId: null, name: customName || "Manual" } as T;
    }
    case "refresh_subscription":
      return { added: 0, updated: mock.servers.length, skipped: 0, subscriptionId: "sub", name: "Demo" } as T;
    case "ping_all": {
      for (const server of mock.servers.filter((item) => !item.info)) {
        await delay(30);
        const pingMs = 30 + Math.round(Math.random() * 220);
        mock.servers = mock.servers.map((item) => (item.id === server.id ? { ...item, pingMs } : item));
        emit("server-ping-updated", { serverId: server.id, pingMs });
      }
      emit("ping-all-finished", null);
      publish();
      return structuredClone(mock) as T;
    }
    case "ping_server":
      mock.servers = mock.servers.map((server) => server.id === args?.id ? { ...server, pingMs: 25 + Math.round(Math.random() * 80) } : server);
      publish();
      return structuredClone(mock) as T;
    case "get_channel_quality":
      if (mock.connection.status !== "connected") return { pingMs: null, jitterMs: 0, packetLoss: 100 } as T;
      return { pingMs: 42, jitterMs: 3, packetLoss: 0 } as T;
    case "update_settings": {
      const patch = (args?.patch ?? {}) as SettingsPatch;
      mock.settings = { ...mock.settings, ...patch };
      publish();
      return structuredClone(mock) as T;
    }
    case "exit_info":
      if (mock.connection.status !== "connected") return null as T;
      return { ip: "104.26.12.44", country: "Germany", code: "DE" } as T;
    case "open_external":
      window.open(String(args?.url), "_blank", "noopener");
      return undefined as T;
    case "validate_app_executable": {
      const input = String(args?.input ?? "").trim().toLowerCase();
      if (input === "chrome.exe" || input === "notepad.exe") return input as T;
      throw new Error("Программа не найдена среди запущенных или установленных. Выберите её через кнопку «Обзор»");
    }
    case "list_running_executables":
      return ["chrome.exe", "notepad.exe"] as T;
    case "browse_app_executable":
      return "" as T;
    case "detect_conflicting_apps":
      return [] as T;
    case "kill_conflicting_apps":
      return undefined as T;
    case "set_hotkey_recording":
      return undefined as T;
    case "set_overlay_visible": {
      const visible = Boolean(args?.visible);
      mock.settings.overlayEnabled = visible;
      emit("overlay-visibility-changed", visible);
      publish();
      return undefined as T;
    }
    case "toggle_overlay": {
      mock.settings.overlayEnabled = !mock.settings.overlayEnabled;
      emit("overlay-visibility-changed", mock.settings.overlayEnabled);
      publish();
      return undefined as T;
    }
    case "check_update":
      return {
        currentVersion: mock.appVersion,
        latestVersion: mock.appVersion,
        tagName: `v${mock.appVersion}`,
        body: "",
        downloadUrl: null,
        available: false,
        prerelease: false,
      } as T;
    case "release_channel":
      return { version: mock.appVersion, isBeta: null } as T;
    case "install_update":
      throw new Error("preview");
    case "relaunch_admin":
      throw new Error("preview");
    case "autopilot_get":
      return structuredClone(autopilotPreview) as T;
    case "autopilot_set":
      autopilotPreview = {
        ...autopilotPreview,
        smartAutopilot: Boolean(args?.smartAutopilot),
        autopilotAutoAdd: Boolean(args?.autopilotAutoAdd),
      };
      return structuredClone(autopilotPreview) as T;
    case "autopilot_accept_domain": {
      const domain = String(args?.domain ?? "").trim().toLowerCase();
      if (domain && !autopilotPreview.learnedProxyDomains.some((item) => item === domain)) {
        autopilotPreview.learnedProxyDomains = [...autopilotPreview.learnedProxyDomains, domain];
      }
      emit("autopilot-healed", { domain, auto: false });
      return structuredClone(autopilotPreview) as T;
    }
    case "autopilot_forget_domain":
      autopilotPreview.learnedProxyDomains = autopilotPreview.learnedProxyDomains.filter(
        (item) => item !== String(args?.domain ?? "").trim().toLowerCase(),
      );
      return structuredClone(autopilotPreview) as T;
    case "autopilot_clear_learned":
      autopilotPreview.learnedProxyDomains = [];
      return structuredClone(autopilotPreview) as T;
    default:
      throw new Error(`unknown command ${command}`);
  }
}

function delay(ms: number) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

export async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) return mockInvoke<T>(command, args);
  const { invoke: tauriInvoke } = await import("@tauri-apps/api/core");
  return tauriInvoke<T>(command, args);
}

export async function onEvent<T>(name: string, handler: (payload: T) => void): Promise<() => void> {
  if (!isTauri()) {
    const set = bus.get(name) ?? new Set();
    const wrapped: Handler = (payload) => handler(payload as T);
    set.add(wrapped);
    bus.set(name, set);
    return () => set.delete(wrapped);
  }
  const { listen } = await import("@tauri-apps/api/event");
  const unlisten = await listen<T>(name, (event) => handler(event.payload));
  return () => {
    unlisten();
  };
}

export function listenEvent<T>(name: string, handler: (payload: T) => void): () => void {
  let alive = true;
  let unlisten: (() => void) | undefined;
  void onEvent<T>(name, (payload) => {
    if (alive) handler(payload);
  }).then((stop) => {
    if (!alive) {
      stop();
      return;
    }
    unlisten = stop;
  });
  return () => {
    alive = false;
    const stop = unlisten;
    unlisten = undefined;
    stop?.();
  };
}

export const api = {
  getState: () => invoke<UiState>("get_state"),
  getLogs: () => invoke<string[]>("get_logs"),
  clearLogs: () => invoke<void>("clear_logs"),
  connect: () => invoke<UiState>("connect"),
  disconnect: () => invoke<UiState>("disconnect"),
  setMode: (mode: "system" | "tun") => invoke<UiState>("set_mode", { mode }),
  selectServer: (id: string) => invoke<UiState>("select_server", { id }),
  deleteServer: (id: string) => invoke<UiState>("delete_server", { id }),
  deleteSubscription: (id: string) => invoke<UiState>("delete_subscription", { id }),
  importText: (text: string) => invoke<ImportResult>("import_text", { textValue: text }),
  importClipboard: () => invoke<ImportResult>("import_clipboard"),
  importConfiguration: ({ kind, text, name, allowInsecure }: ImportConfigurationPayload) =>
    invoke<ImportResult>("import_configuration", {
      kind,
      textValue: text,
      customName: name ?? null,
      allowInsecure,
    }),
  refreshSubscription: (id: string) => invoke<ImportResult>("refresh_subscription", { id }),
  pingAll: () => invoke<UiState>("ping_all"),
  pingServer: (id: string) => invoke<UiState>("ping_server", { id }),
  updateSettings: (patch: SettingsPatch) => invoke<UiState>("update_settings", { patch }),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  releaseChannel: () => invoke<ReleaseChannel>("release_channel"),
  installUpdate: (url: string) => invoke<void>("install_update", { url }),
  setOverlayVisible: (visible: boolean) => invoke<void>("set_overlay_visible", { visible }),
  exitInfo: () => invoke<ExitInfo | null>("exit_info"),
  relaunchAdmin: () => invoke<void>("relaunch_admin"),
  openExternal: (url: string) => invoke<void>("open_external", { url }),
  validateAppExecutable: (input: string) => invoke<string>("validate_app_executable", { input }),
  listRunningExecutables: () => invoke<string[]>("list_running_executables"),
  browseAppExecutable: () => invoke<string>("browse_app_executable"),
};

export type { Traffic };
