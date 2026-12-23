import { create } from "zustand";
import { api, listenEvent } from "../lib/api";
import { explain, t } from "../lib/i18n";
import { isSuspended } from "../lib/presence";
import { readStoredTheme, writeStoredTheme } from "../lib/theme";
import { displayName } from "../lib/format";
import { readCachedBeta, sameAppVersion, writeCachedBeta } from "../lib/version";
import type { ExitInfo, ImportConfigurationPayload, ImportResult, Language, PingResult, ServerView, SettingsPatch, SpeedSample, Tab, Traffic, UiState } from "../types";

interface Toast {
  id: string;
  text: string;
  tone?: "error";
}

const SUBSCRIPTION_STORAGE_KEY = "fluxtun.subscriptionAutoUpdate";
const LOG_LIMIT = 100;
const SAMPLE_LIMIT = 60;
const PING_HISTORY = 7;
let visibleRefresh = false;

function readStoredSubscriptionAutoUpdate(): boolean | null {
  try {
    const value = window.localStorage.getItem(SUBSCRIPTION_STORAGE_KEY);
    return value === "true" ? true : value === "false" ? false : null;
  } catch {
    return null;
  }
}

function writeStoredSubscriptionAutoUpdate(value: boolean): void {
  try {
    window.localStorage.setItem(SUBSCRIPTION_STORAGE_KEY, String(value));
  } catch {
    return;
  }
}

const initial: UiState = {
  settings: {
    mode: "system",
    theme: readStoredTheme() ?? "dark",
    accent: "violet",
    language: "ru",
    autostart: false,
    autoConnect: false,
    closeToTray: true,
    selectedServerId: null,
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
    subscriptionAutoUpdate: readStoredSubscriptionAutoUpdate() ?? true,
    coreEngine: "auto",
    overlayEnabled: false,
    overlayHotkey: "Alt+V",
    hotkeyLocked: false,
    deviceHwid: "",
    gameVoiceBooster: true,
    autoFailover: true,
  },
  subscriptions: [],
  servers: [],
  connection: {
    status: "disconnected",
    serverId: null,
    connectedAt: null,
    error: null,
    isAdmin: false,
    coreFound: false,
    activeCoreEngine: "",
  },
  appVersion: "1.3.3",
};

interface AppStore {
  ready: boolean;
  state: UiState;
  logs: string[];
  traffic: Traffic;
  samples: SpeedSample[];
  sampleAt: number;
  sessionUp: number;
  sessionDown: number;
  exitInfo: ExitInfo | null;
  tab: Tab;
  sheetOpen: boolean;
  adminOpen: boolean;
  supportOpen: boolean;
  importOpen: boolean;
  toasts: Toast[];
  pinging: boolean;
  pingingIds: string[];
  pingingGroups: string[];
  pingHistory: Record<string, number[]>;
  isBeta: boolean;
  setTab: (tab: Tab) => void;
  setSheet: (open: boolean) => void;
  setAdmin: (open: boolean) => void;
  setSupport: (open: boolean) => void;
  setImport: (open: boolean) => void;
  pushToast: (text: string, tone?: "error") => void;
  dismiss: (id: string) => void;
  boot: () => Promise<() => void>;
  connect: () => Promise<void>;
  disconnect: () => Promise<void>;
  setMode: (mode: "system" | "tun") => Promise<void>;
  selectServer: (id: string) => Promise<void>;
  removeServer: (id: string) => Promise<void>;
  removeSubscription: (id: string) => Promise<void>;
  importClipboard: () => Promise<void>;
  importText: (text: string) => Promise<void>;
  importConfiguration: (payload: ImportConfigurationPayload) => Promise<boolean>;
  refreshSubscription: (id: string) => Promise<void>;
  syncOnLaunch: () => Promise<void>;
  pingAll: () => Promise<void>;
  pingOne: (id: string) => Promise<void>;
  pingGroup: (id: string) => Promise<void>;
  patchSettings: (patch: SettingsPatch) => Promise<void>;
  refreshReleaseChannel: () => Promise<void>;
  refreshExit: () => Promise<void>;
  refreshVisible: () => Promise<void>;
  clearLogs: () => Promise<void>;
  relaunch: () => Promise<void>;
}

function language(): Language {
  return useApp.getState().state.settings.language;
}

let releaseChannelTicket = 0;
const STARTUP_PING_TRIES = 2;

function playableIds(servers: ServerView[]): string[] {
  return servers.filter((server) => !server.info && !server.isDivider).map((server) => server.id);
}

function carryPings(previous: ServerView[], next: ServerView[]): ServerView[] {
  const saved = new Map(previous.map((server) => [server.id, server.pingMs]));
  return next.map((server) => {
    if (server.pingMs != null) return server;
    const prior = saved.get(server.id);
    if (prior != null) return { ...server, pingMs: prior };
    return server;
  });
}

function sleep(ms: number) {
  return new Promise<void>((resolve) => {
    window.setTimeout(resolve, ms);
  });
}

async function measureServerPing(id: string, tries: number): Promise<number | null> {
  for (let attempt = 0; attempt < tries; attempt += 1) {
    try {
      const next = await api.pingServer(id);
      const measured = next.servers.find((server) => server.id === id)?.pingMs;
      if (measured != null && measured > 0) return measured;
    } catch {
    }
    if (attempt + 1 < tries) await sleep(250);
  }
  return null;
}

function measuredPing(pingMs: number | null | undefined) {
  return pingMs != null && pingMs > 0 ? pingMs : 0;
}

async function guard(work: () => Promise<void>) {
  try {
    await work();
  } catch (error) {
    const message = explain(language(), error);
    if (message === "need_admin") {
      useApp.getState().setAdmin(true);
      return;
    }
    useApp.getState().pushToast(message);
  }
}

function rememberPing(history: Record<string, number[]>, id: string, pingMs: number | null | undefined) {
  if (pingMs == null) return history;
  const sample = pingMs > 0 ? pingMs : 0;
  return { ...history, [id]: [...(history[id] ?? []), sample].slice(-PING_HISTORY) };
}

function toastImport(result: ImportResult) {
  const lang = language();
  useApp.getState().pushToast(
    `${t(lang, "importDone")}: ${result.name} · ${result.added} ${t(lang, "added")}, ${result.updated} ${t(lang, "updated")}`,
  );
}

export const useApp = create<AppStore>((set, get) => ({
  ready: false,
  state: initial,
  logs: [],
  traffic: { up: 0, down: 0 },
  samples: [],
  sampleAt: 0,
  sessionUp: 0,
  sessionDown: 0,
  exitInfo: null,
  tab: "home",
  sheetOpen: false,
  adminOpen: false,
  supportOpen: false,
  importOpen: false,
  toasts: [],
  pinging: false,
  pingingIds: [],
  pingingGroups: [],
  pingHistory: {},
  isBeta: readCachedBeta(initial.appVersion),
  setTab: (tab) => set({ tab, sheetOpen: false }),
  setSheet: (sheetOpen) => set({ sheetOpen }),
  setAdmin: (adminOpen) => set({ adminOpen }),
  setSupport: (supportOpen) => set({ supportOpen }),
  setImport: (importOpen) => set({ importOpen }),
  pushToast: (text, tone) => {
    const id = crypto.randomUUID();
    set((store) => ({ toasts: [...store.toasts.slice(-3), { id, text, tone }] }));
    window.setTimeout(() => get().dismiss(id), 3400);
  },
  dismiss: (id) => set((store) => ({ toasts: store.toasts.filter((toast) => toast.id !== id) })),
  refreshReleaseChannel: async () => {
    const version = get().state.appVersion;
    const ticket = ++releaseChannelTicket;
    set({ isBeta: readCachedBeta(version) });
    try {
      const channel = await api.releaseChannel();
      if (ticket !== releaseChannelTicket || !sameAppVersion(get().state.appVersion, version)) return;
      if (!sameAppVersion(channel.version, version) || typeof channel.isBeta !== "boolean") {
        set({ isBeta: readCachedBeta(version) });
        return;
      }
      writeCachedBeta(version, channel.isBeta);
      if (ticket !== releaseChannelTicket || !sameAppVersion(get().state.appVersion, version)) return;
      set({ isBeta: channel.isBeta });
    } catch {
      if (ticket !== releaseChannelTicket || !sameAppVersion(get().state.appVersion, version)) return;
      set({ isBeta: readCachedBeta(version) });
    }
  },
  refreshVisible: async () => {
    if (visibleRefresh) return;
    visibleRefresh = true;
    try {
      const next = await api.getState();
      set((store) => ({
        state: {
          ...next,
          servers: carryPings(store.state.servers, next.servers),
        },
      }));
    } catch {
      return;
    } finally {
      visibleRefresh = false;
    }
  },
  boot: async () => {
    const unsubs: Array<() => void> = [];
    unsubs.push(listenEvent<UiState>("core-state", (next) => {
      if (next.connection.error?.includes("need_admin")) get().setAdmin(true);
      const previousVersion = get().state.appVersion;
      set((store) => {
        const connected = next.connection.status === "connected";
        const stayed = connected && store.state.connection.status === "connected";
        return {
          state: {
            ...next,
            servers: carryPings(store.state.servers, next.servers),
          },
          traffic: connected ? store.traffic : { up: 0, down: 0 },
          samples: stayed ? store.samples : [],
          sampleAt: stayed ? store.sampleAt : 0,
          sessionUp: stayed ? store.sessionUp : 0,
          sessionDown: stayed ? store.sessionDown : 0,
          exitInfo: connected ? store.exitInfo : null,
        };
      });
      if (!sameAppVersion(next.appVersion, previousVersion)) {
        set({ isBeta: readCachedBeta(next.appVersion) });
        void get().refreshReleaseChannel();
      }
    }));
    unsubs.push(listenEvent<boolean>("overlay-visibility-changed", (visible) => {
      set((store) => ({
        state: {
          ...store.state,
          settings: { ...store.state.settings, overlayEnabled: visible },
        },
      }));
    }));
    unsubs.push(listenEvent<string>("core-log", (line) => {
      set((store) => ({ logs: [...store.logs, line].slice(-LOG_LIMIT) }));
    }));
    unsubs.push(listenEvent<string>("subscription-notice", (text) => {
      const message = text.trim();
      if (message) get().pushToast(message);
    }));
    unsubs.push(listenEvent<PingResult>("server-ping-updated", ({ serverId, pingMs }) => {
      const sample = measuredPing(pingMs);
      set((store) => ({
        pingingIds: store.pingingIds.filter((id) => id !== serverId),
        pingHistory: rememberPing(store.pingHistory, serverId, sample),
        state: {
          ...store.state,
          servers: store.state.servers.map((server) => (server.id === serverId ? { ...server, pingMs: sample } : server)),
        },
      }));
    }));
    unsubs.push(listenEvent("ping-all-finished", () => {
      set({ pinging: false, pingingIds: [] });
    }));
    unsubs.push(listenEvent<{ serverId: string; serverName: string }>("server-failover", (payload) => {
      const name = displayName(payload.serverName || "");
      if (!name) return;
      get().pushToast(t(language(), "failoverToast").replace("{name}", name));
    }));
    unsubs.push(listenEvent<ExitInfo>("exit-info", (exitInfo) => {
      if (!exitInfo?.ip) return;
      set({ exitInfo });
    }));
    unsubs.push(listenEvent<Traffic>("traffic", (traffic) => {
      if (isSuspended()) return;
      set((store) => {
        if (store.state.connection.status !== "connected") return { traffic };
        const now = Date.now();
        const dt = store.sampleAt ? Math.min(2, (now - store.sampleAt) / 1000) : 1;
        return {
          traffic,
          sampleAt: now,
          sessionUp: store.sessionUp + traffic.up * dt,
          sessionDown: store.sessionDown + traffic.down * dt,
          samples: [...store.samples, { up: traffic.up, down: traffic.down }].slice(-SAMPLE_LIMIT),
        };
      });
    }));
    try {
      const [state, logs] = await Promise.all([api.getState(), api.getLogs()]);
      if (state.connection.error?.includes("need_admin")) get().setAdmin(true);
      const storedTheme = readStoredTheme();
      const storedAuto = readStoredSubscriptionAutoUpdate();
      const restored = {
        ...state,
        settings: {
          ...state.settings,
          ...(storedTheme ? { theme: storedTheme } : {}),
          ...(storedAuto !== null ? { subscriptionAutoUpdate: storedAuto } : {}),
        },
      };
      const patch: SettingsPatch = {};
      if (storedTheme && state.settings.theme !== storedTheme) patch.theme = storedTheme;
      if (storedAuto !== null && state.settings.subscriptionAutoUpdate !== storedAuto) {
        patch.subscriptionAutoUpdate = storedAuto;
      }
      if (Object.keys(patch).length > 0) {
        void api.updateSettings(patch).catch(() => {});
      }
      set({
        ready: true,
        state: restored,
        logs: logs.slice(-LOG_LIMIT),
        isBeta: readCachedBeta(restored.appVersion),
        traffic: state.connection.status === "connected" ? get().traffic : { up: 0, down: 0 },
      });
      void get().refreshReleaseChannel();
    } catch (error) {
      set({ ready: true });
      void get().refreshReleaseChannel();
      get().pushToast(explain(language(), error));
    }
    return () => unsubs.forEach((unsub) => unsub());
  },
  connect: () => guard(async () => { await api.connect(); }),
  disconnect: () => guard(async () => { await api.disconnect(); }),
  setMode: (mode) => guard(async () => { await api.setMode(mode); }),
  selectServer: (id) => guard(async () => {
    await api.selectServer(id);
    set({ sheetOpen: false });
  }),
  removeServer: (id) => guard(async () => { await api.deleteServer(id); }),
  removeSubscription: (id) => guard(async () => { await api.deleteSubscription(id); }),
  importClipboard: () => guard(async () => {
    const result = await api.importClipboard();
    toastImport(result);
    set({ tab: "servers", sheetOpen: false });
  }),
  importText: (text) => guard(async () => {
    const result = await api.importText(text);
    toastImport(result);
    set({ tab: "servers", sheetOpen: false });
  }),
  importConfiguration: async (payload) => {
    try {
      const result = await api.importConfiguration(payload);
      toastImport(result);
      set({ tab: "servers", sheetOpen: false, importOpen: false });
      return true;
    } catch (error) {
      get().pushToast(explain(language(), error), "error");
      return false;
    }
  },
  refreshSubscription: (id) => guard(async () => {
    const result = await api.refreshSubscription(id);
    if (result.empty) {
      useApp.getState().pushToast(t(language(), "subscriptionEmpty"));
    } else {
      toastImport(result);
    }
  }),
  syncOnLaunch: async () => {
    if (get().state.settings.subscriptionAutoUpdate !== false) {
      for (const id of get().state.subscriptions.map((item) => item.id)) {
        try {
          await api.refreshSubscription(id);
        } catch {
        }
      }
      try {
        const fresh = await api.getState();
        set((store) => ({
          state: {
            ...store.state,
            subscriptions: fresh.subscriptions,
            servers: carryPings(store.state.servers, fresh.servers),
          },
        }));
      } catch {
      }
    }
    if (!isSuspended()) await get().pingAll();
  },
  pingAll: async () => {
    const ids = playableIds(get().state.servers);
    if (ids.length === 0 || get().pinging) return;
    set({ pinging: true, pingingIds: ids });
    try {
      await api.pingAll();
    } catch (error) {
      const message = explain(language(), error);
      if (message === "need_admin") get().setAdmin(true);
      else get().pushToast(message);
    } finally {
      set((store) => ({
        pinging: false,
        pingingIds: [],
        state: {
          ...store.state,
          servers: store.state.servers.map((server) =>
            ids.includes(server.id) && server.pingMs == null ? { ...server, pingMs: 0 } : server,
          ),
        },
      }));
    }
  },
  pingGroup: (id) => guard(async () => {
    if (get().pingingGroups.includes(id)) return;
    const ids = playableIds(get().state.servers).filter((serverId) => {
      const server = get().state.servers.find((item) => item.id === serverId);
      if (!server) return false;
      return id === "manual" ? !server.subscriptionId : server.subscriptionId === id;
    });
    if (ids.length === 0) return;
    set((store) => ({
      pingingGroups: [...store.pingingGroups, id],
      pingingIds: [...new Set([...store.pingingIds, ...ids])],
    }));
    try {
      await api.pingSubscription(id);
    } catch (error) {
      const message = explain(language(), error);
      if (message === "need_admin") get().setAdmin(true);
      else get().pushToast(message);
    } finally {
      set((store) => ({
        pingingGroups: store.pingingGroups.filter((item) => item !== id),
        pingingIds: store.pingingIds.filter((item) => !ids.includes(item)),
        state: {
          ...store.state,
          servers: store.state.servers.map((server) =>
            ids.includes(server.id) && server.pingMs == null ? { ...server, pingMs: 0 } : server,
          ),
        },
      }));
    }
  }),
  pingOne: (id) => guard(async () => {
    if (id === "auto") {
      await get().pingAll();
      return;
    }
    set((store) => ({ pingingIds: store.pingingIds.includes(id) ? store.pingingIds : [...store.pingingIds, id] }));
    try {
      const measured = measuredPing(await measureServerPing(id, STARTUP_PING_TRIES));
      set((store) => ({
        pingHistory: rememberPing(store.pingHistory, id, measured),
        state: {
          ...store.state,
          servers: store.state.servers.map((server) => (server.id === id ? { ...server, pingMs: measured } : server)),
        },
      }));
    } finally {
      set((store) => ({ pingingIds: store.pingingIds.filter((item) => item !== id) }));
    }
  }),
  patchSettings: (patch) => guard(async () => {
    await api.updateSettings(patch);
    if (patch.theme) writeStoredTheme(patch.theme);
    if (patch.subscriptionAutoUpdate !== undefined) {
      writeStoredSubscriptionAutoUpdate(patch.subscriptionAutoUpdate);
    }
  }),
  refreshExit: async () => {
    try {
      const exitInfo = await api.exitInfo();
      set({ exitInfo });
    } catch {
      set({ exitInfo: null });
    }
  },
  clearLogs: () => guard(async () => {
    await api.clearLogs();
    set({ logs: [] });
  }),
  relaunch: () => guard(async () => { await api.relaunchAdmin(); }),
}));
