import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { ConnectButton } from "./ConnectButton";
import { PingSparkline } from "./PingSparkline";
import { CountryFlag } from "./CountryFlag";
import { ActivityIcon, AutoRouteIcon, ChevronRight, DownIcon, RefreshCwIcon, UpIcon } from "./Icons";
import { Sparkline } from "./SpeedChart";
import { useServerMenu } from "./ServerMenu";
import { autoServerNode, autoServerParts, bestAutoServer, isAutoServerId } from "../lib/autoServer";
import { displayName, formatDuration, formatPing, formatRate, formatTotal, pingTone } from "../lib/format";
import { t } from "../lib/i18n";
import { isSuspended, subscribePresence } from "../lib/presence";
import { useApp } from "../store/useApp";
import type { ServerView } from "../types";

const noPings: number[] = [];

export function HomeView() {
  const state = useApp((store) => store.state);
  const traffic = useApp((store) => store.traffic);
  const samples = useApp((store) => store.samples);
  const sessionUp = useApp((store) => store.sessionUp);
  const sessionDown = useApp((store) => store.sessionDown);
  const exitInfo = useApp((store) => store.exitInfo);
  const refreshExit = useApp((store) => store.refreshExit);
  const connect = useApp((store) => store.connect);
  const disconnect = useApp((store) => store.disconnect);
  const setTab = useApp((store) => store.setTab);
  const selectServer = useApp((store) => store.selectServer);
  const pingOne = useApp((store) => store.pingOne);
  const pingAll = useApp((store) => store.pingAll);
  const pinging = useApp((store) => store.pinging);
  const pingingIds = useApp((store) => store.pingingIds);
  const pushToast = useApp((store) => store.pushToast);
  const lang = state.settings.language;
  const pingHistory = useApp((store) => store.pingHistory);
  const status = state.connection.status;
  const autoSelected = isAutoServerId(state.settings.selectedServerId);
  const autoBest = bestAutoServer(state.servers);
  const autoLive = autoSelected && (status === "connected" || status === "connecting");
  const resolvedAuto = autoLive
    ? autoServerNode(state.servers, state.connection.serverId, true)
    : autoBest;
  const autoParts = autoSelected
    ? autoServerParts(state.servers, autoLive ? state.connection.serverId : autoBest?.id, autoLive, lang, state.subscriptions)
    : null;
  const server = autoSelected
    ? resolvedAuto
    : state.servers.find((item) => item.id === state.settings.selectedServerId && !item.info);
  const [now, setNow] = useState(() => Date.now());
  const [testing, setTesting] = useState(false);
  const menu = useServerMenu();

  useEffect(() => {
    let timer = 0;
    const stop = () => {
      if (!timer) return;
      window.clearInterval(timer);
      timer = 0;
    };
    const start = () => {
      if (timer || isSuspended()) return;
      setNow(Date.now());
      timer = window.setInterval(() => setNow(Date.now()), 1000);
    };
    start();
    const unsub = subscribePresence((hidden) => {
      if (hidden) stop();
      else start();
    });
    return () => {
      stop();
      unsub();
    };
  }, []);

  useEffect(() => {
    if (status !== "connected") return;
    let timer = 0;
    const stop = () => {
      if (!timer) return;
      window.clearInterval(timer);
      timer = 0;
    };
    const start = () => {
      if (timer || isSuspended()) return;
      timer = window.setInterval(() => void refreshExit(), 15000);
    };
    const retries = [1200, 2000, 2800, 3600, 4400].map((delay) => window.setTimeout(() => void refreshExit(), delay));
    if (!isSuspended()) {
      void refreshExit();
    }
    start();
    const unsub = subscribePresence((hidden) => {
      if (hidden) stop();
      else start();
    });
    return () => {
      stop();
      retries.forEach((id) => window.clearTimeout(id));
      unsub();
    };
  }, [status, refreshExit]);

  const quick = quickPick(state.servers);
  const showQuick = state.subscriptions.some(
    (sub) => state.servers.filter((s) => s.subscriptionId === sub.id && !s.info && !s.isDivider).length > 2,
  );
  const elapsed = status === "connected" && state.connection.connectedAt ? now - state.connection.connectedAt : 0;
  const live = status === "connected";
  const history = live ? samples.slice(-30) : [];
  const downNow = live ? traffic.down : 0;
  const upNow = live ? traffic.up : 0;
  const label = status === "connected"
    ? t(lang, "badgeOn")
    : status === "connecting"
      ? t(lang, "statusConnecting")
      : status === "error"
        ? state.connection.error || t(lang, "badgeOff")
        : t(lang, "badgeOff");

  return (
    <div className="dash">
      {!state.connection.coreFound ? <div className="banner">{t(lang, "coreMissing")}</div> : null}
      <section className="dash-top">
        <div className="hero glass py-4">
          <ConnectButton status={status} onClick={() => void (status === "connected" ? disconnect() : connect())} />
          <div className="hero-copy min-w-0 px-5">
            <div className="flex items-center gap-2 text-[12px] font-semibold leading-[1.3] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>
              <span className={`status-dot ${status === "connected" ? "on" : status === "connecting" ? "busy" : status === "error" ? "bad" : ""}`} />
              <span>{label}</span>
            </div>
            <div className="timer text-[24px] font-bold leading-[1.2] tracking-[-0.025em]" style={{ fontVariantNumeric: "tabular-nums" }}>{formatDuration(elapsed)}</div>
            <div className="text-[12.5px] leading-[1.35] tracking-[-0.005em]" style={{ color: "var(--muted)", opacity: 0.85 }}>
              {status === "connected" ? t(lang, "tapToDisconnect") : t(lang, "tapToConnect")}
            </div>
          </div>
        </div>
        <div className="server-stack h-full flex flex-col justify-between">
          <button
            type="button"
            className="server-card glass group min-w-0 flex-1 cursor-pointer transition hover:bg-white/10 hover:border-white/25 active:scale-[0.99]"
            onClick={() => setTab("servers")}
          >
            {autoSelected ? (
              <span className="auto-server-icon shrink-0" aria-hidden>
                <AutoRouteIcon width={18} height={18} />
              </span>
            ) : (
              <CountryFlag code={server ? server.flag : ""} className="shrink-0" />
            )}
            <span className="flex min-w-0 flex-col">
              {autoSelected ? (
                <>
                  <span className="truncate text-sm font-semibold sm:text-base">{t(lang, "autoServer")}</span>
                  {autoParts ? (
                    <span
                      className={`auto-server-meta mt-0.5 text-xs font-medium leading-tight tabular-nums ${state.settings.theme === "monochrome" ? "text-neutral-400" : ""}`}
                      style={
                        state.settings.theme === "monochrome"
                          ? undefined
                          : {
                              color:
                                state.settings.theme === "light"
                                  ? "color-mix(in srgb, var(--accent) 78%, #1c2030)"
                                  : "var(--accent)",
                            }
                      }
                    >
                      <span className="min-w-0 truncate">{autoParts.name}</span>
                      <span className="shrink-0">·</span>
                      <span className="min-w-0 truncate">{autoParts.source}</span>
                      {autoParts.ping ? <span className="shrink-0">({autoParts.ping})</span> : null}
                    </span>
                  ) : (
                    <span className="mt-0.5 truncate text-xs font-medium leading-tight" style={{ color: "var(--muted)" }}>
                      {t(lang, "autoServerHint")}
                    </span>
                  )}
                </>
              ) : server ? (
                <>
                  <span className="truncate text-sm font-semibold sm:text-base">{displayName(server.name)}</span>
                  <span
                    className={`mt-0.5 truncate text-xs font-medium leading-tight ${state.settings.theme === "monochrome" ? "text-neutral-400" : ""}`}
                    style={
                      state.settings.theme === "monochrome"
                        ? undefined
                        : {
                            color:
                              state.settings.theme === "light"
                                ? "color-mix(in srgb, var(--accent) 78%, #1c2030)"
                                : "var(--accent)",
                          }
                    }
                  >
                    {server.label}
                  </span>
                </>
              ) : (
                <span className="truncate text-sm font-semibold sm:text-base">{t(lang, "selectServer")}</span>
              )}
            </span>
            <span className="ml-auto flex shrink-0 items-center gap-2.5">
              {server ? (
                <span className={`ping ${pingingIds.includes(server.id) && !(server.pingMs != null && server.pingMs > 0) ? "none" : pingTone(server.pingMs)}`}>
                  <PingSparkline samples={pingHistory[server.id] ?? noPings} />
                  {pingingIds.includes(server.id) && !(server.pingMs != null && server.pingMs > 0) ? (
                    <i className="ping-spinner" />
                  ) : server.pingMs != null && server.pingMs > 0 ? (
                    formatPing(server.pingMs)
                  ) : server.pingMs == null ? (
                    "—"
                  ) : (
                    <X className="ping-x h-3.5 w-3.5 shrink-0" aria-label="timeout" />
                  )}
                </span>
              ) : null}
              <ChevronRight className="chevron h-4 w-4 text-white/50 transition-transform group-hover:translate-x-0.5" />
            </span>
          </button>
          <button
            type="button"
            className="ping-test glass-pill"
            disabled={(!server && !autoSelected) || testing}
            onClick={() => {
              setTesting(true);
              const work = autoSelected ? pingAll() : server ? pingOne(server.id) : Promise.resolve();
              void work.finally(() => setTesting(false));
            }}
          >
            <ActivityIcon className={testing ? "icon-busy" : ""} width={16} height={16} />
            {t(lang, "testPing")}
          </button>
        </div>
      </section>
      <section className="telemetry">
        <div className="section-label">{t(lang, "telemetry")}</div>
        <div className="grid grid-cols-2 gap-3">
          <article className="speed-card down glass">
            <div className="relative z-10 pb-7">
              <div className="speed-meta">
                <DownIcon width={14} height={14} />
                <span>{t(lang, "download")}</span>
              </div>
              <div className="speed-value tabular-nums">{formatRate(downNow)}</div>
            </div>
            <div className="absolute inset-x-0 bottom-0 h-[28px] pointer-events-none">
              <Sparkline values={history.map((sample) => sample.down)} gradientId="spark-down" color="#38BDF8" />
            </div>
          </article>
          <article className="speed-card up glass">
            <div className="relative z-10 pb-7">
              <div className="speed-meta">
                <UpIcon width={14} height={14} />
                <span>{t(lang, "upload")}</span>
              </div>
              <div className="speed-value tabular-nums">{formatRate(upNow)}</div>
            </div>
            <div className="absolute inset-x-0 bottom-0 h-[28px] pointer-events-none">
              <Sparkline values={history.map((sample) => sample.up)} gradientId="spark-up" color="#818CF8" colorEnd="#34D399" />
            </div>
          </article>
        </div>
        <div className="tele-stats glass grid grid-cols-3 py-2.5 px-4">
          <div className="stat">
            <em>{t(lang, "sessionDown")}</em>
            <b className="tabular-nums">{formatTotal(sessionDown)}</b>
          </div>
          <div className="stat">
            <em>{t(lang, "sessionUp")}</em>
            <b className="tabular-nums">{formatTotal(sessionUp)}</b>
          </div>
          {exitInfo ? (
            <button
              type="button"
              className="stat copyable"
              title={exitInfo.country}
              onClick={() => {
                void navigator.clipboard.writeText(exitInfo.ip).then(() => pushToast(t(lang, "copiedIp")));
              }}
            >
              <em>{t(lang, "exitIp")}</em>
              <span className="ip-line">
                <CountryFlag code={exitInfo.code} />
                <b className="tabular-nums">{exitInfo.ip}</b>
              </span>
            </button>
          ) : (
            <div className="stat">
              <em>{t(lang, "exitIp")}</em>
              <b>{t(lang, "exitUnknown")}</b>
            </div>
          )}
        </div>
      </section>
      {showQuick ? (
        <section className="quick overflow-hidden">
          <div className="quick-head">
            <div className="section-label">{t(lang, "quickPick")}</div>
            <button
              type="button"
              className="quick-refresh"
              disabled={pinging || quick.length === 0}
              aria-label={t(lang, "pingAllTip")}
              onClick={() => void pingAll()}
            >
              <RefreshCwIcon className={pinging ? "icon-spin" : ""} width={15} height={15} />
            </button>
          </div>
          <div className="quick-grid grid grid-cols-2 gap-3 overflow-hidden">
            {quick.length === 0 ? (
              <p className="text-sm" style={{ color: "var(--muted)" }}>{t(lang, "emptyServers")}</p>
            ) : quick.map((item) => (
              <QuickRow
                key={item.id}
                server={item}
                busy={pingingIds.includes(item.id)}
                selected={item.id === state.settings.selectedServerId}
                onSelect={() => void selectServer(item.id)}
                onMenu={(x, y) => menu.open(item, x, y)}
              />
            ))}
          </div>
        </section>
      ) : null}
      {menu.layer}
    </div>
  );
}

function quickKey(server: ServerView): string {
  return `${displayName(server.name)}|${server.server.trim().toLowerCase()}:${server.port}`;
}

function isQuickStub(server: ServerView): boolean {
  const name = displayName(server.name).trim();
  const raw = server.name.trim();
  const blob = `${raw} ${name}`;
  if (/[⬇↓⤵️👇]/.test(blob)) return true;
  if (/^⚠/.test(name) || /^⚠/.test(raw)) return true;
  if (/резервн\w*\s+сервер/i.test(blob) || /reserve\s+servers?/i.test(blob)) return true;
  const letters = blob.replace(/[^\p{L}\p{N}]/gu, "");
  return letters.length < 2;
}

function quickPick(servers: ServerView[]): ServerView[] {
  const seen = new Set<string>();
  const unique: ServerView[] = [];
  for (const item of servers) {
    if (item.info || item.isDivider) continue;
    const key = quickKey(item);
    if (seen.has(key)) continue;
    seen.add(key);
    unique.push(item);
  }
  const real = unique.filter((item) => !isQuickStub(item));
  const pool = real.length >= 4 ? real : unique;
  const ranked = pool.filter((item) => item.pingMs != null && item.pingMs > 0);
  ranked.sort((left, right) => (left.pingMs ?? 0) - (right.pingMs ?? 0));
  const picked: ServerView[] = [];
  const used = new Set<string>();
  for (const item of ranked) {
    if (picked.length >= 4) break;
    picked.push(item);
    used.add(item.id);
  }
  if (picked.length < 4) {
    for (const item of pool) {
      if (picked.length >= 4) break;
      if (used.has(item.id)) continue;
      picked.push(item);
      used.add(item.id);
    }
  }
  return picked;
}

function QuickRow({
  server,
  busy,
  selected,
  onSelect,
  onMenu,
}: {
  server: ServerView;
  busy: boolean;
  selected: boolean;
  onSelect: () => void;
  onMenu: (x: number, y: number) => void;
}) {
  const samples = useApp((store) => store.pingHistory[server.id] ?? noPings);
  return (
    <button
      className={selected ? "quick-row glass selected min-h-[54px] min-w-0 py-2.5 px-3.5" : "quick-row glass min-h-[54px] min-w-0 py-2.5 px-3.5"}
      onClick={onSelect}
      onContextMenu={(event) => {
        event.preventDefault();
        onMenu(event.clientX, event.clientY);
      }}
    >
      <CountryFlag code={server.flag} />
      <span className="min-w-0 flex-1 text-left">
        <span className="block truncate text-sm font-semibold">{displayName(server.name)}</span>
        <span className="block truncate text-xs" style={{ color: "var(--muted)" }}>{server.label}</span>
      </span>
      <span className={`ping ${busy ? "none" : pingTone(server.pingMs)}`}>
        <PingSparkline samples={samples} />
        {busy && !(server.pingMs != null && server.pingMs > 0) ? (
          <i className="ping-spinner" />
        ) : server.pingMs != null && server.pingMs > 0 ? (
          formatPing(server.pingMs)
        ) : server.pingMs == null ? (
          "—"
        ) : (
          <X className="ping-x h-3.5 w-3.5 shrink-0" aria-label="timeout" />
        )}
      </span>
    </button>
  );
}
