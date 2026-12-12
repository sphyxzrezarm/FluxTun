import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useState } from "react";
import { Check, Copy } from "lucide-react";
import { ChevronRight } from "./Icons";
import { AutopilotSection } from "./AutopilotSection";
import { GlassSelect } from "./GlassSelect";
import { Switch } from "./Switch";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";
import type { Settings } from "../types";

type Panel = "home" | "rules" | "apps" | "inbound";

export function RoutingView() {
  const settings = useApp((store) => store.state.settings);
  const patch = useApp((store) => store.patchSettings);
  const appVersion = useApp((store) => store.state.appVersion);
  const lang = settings.language;
  const pushToast = useApp((store) => store.pushToast);
  const [panel, setPanel] = useState<Panel>("home");
  const [hwidCopied, setHwidCopied] = useState(false);
  const hwid = settings.deviceHwid?.trim() ?? "";

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="px-4 pb-2 text-[24px] font-bold leading-[1.2] tracking-[-0.025em]">{t(lang, "navRouting")}</div>
      <div className="routing">
        <AnimatePresence mode="wait">
        <motion.div
          key={panel}
          className="routing-page"
          initial={{ opacity: 0, x: 14 }}
          animate={{ opacity: 1, x: 0 }}
          exit={{ opacity: 0, x: -14 }}
          transition={{ duration: 0.18, ease: "easeOut" }}
        >
        {panel === "home" ? (
          <>
          <section className="tunnel glass">
            <div className="tunnel-title">{t(lang, "tunnelTitle")}</div>
            <div className="tunnel-row" style={{ height: "auto", flexDirection: "column", alignItems: "stretch" }}>
              <Switch
                label={t(lang, "gameVoiceBooster")}
                on={settings.gameVoiceBooster}
                onChange={(gameVoiceBooster) => void patch({ gameVoiceBooster })}
              />
              <p className="!mt-1">{t(lang, "gameVoiceHint")}</p>
            </div>
            <button type="button" className="tunnel-row" onClick={() => setPanel("rules")}>
              <span className="min-w-0 flex-1 truncate">{t(lang, "tunnelRules")}</span>
              <ChevronRight className="chevron h-4 w-4" />
            </button>
            <button type="button" className="tunnel-row" onClick={() => setPanel("apps")}>
              <span className="min-w-0 flex-1 truncate">{t(lang, "tunnelApps")}</span>
              <ChevronRight className="chevron h-4 w-4" />
            </button>
            <div className="tunnel-row">
              <Switch
                label={t(lang, "tunnelFragment")}
                on={settings.tlsFragment}
                onChange={(tlsFragment) => void patch({ tlsFragment })}
              />
            </div>
            <div className="tunnel-row">
              <Switch
                label={t(lang, "tunnelMux")}
                on={settings.multiplex}
                onChange={(multiplex) => void patch({ multiplex })}
              />
            </div>
            <div className="tunnel-row">
              <span className="min-w-0 flex-1">{t(lang, "tunnelIp")}</span>
              <GlassSelect
                ariaLabel={t(lang, "tunnelIp")}
                value={settings.ipStrategy}
                onChange={(ipStrategy) => void patch({ ipStrategy: ipStrategy as Settings["ipStrategy"] })}
                options={[
                  { value: "auto", label: t(lang, "ipAuto") },
                  { value: "ipv4", label: t(lang, "ipV4") },
                  { value: "ipv6", label: t(lang, "ipV6") },
                  { value: "ipv4_only", label: t(lang, "ipV4Only") },
                ]}
              />
            </div>
            <button type="button" className="tunnel-row" onClick={() => setPanel("inbound")}>
              <span className="min-w-0 flex-1 truncate">{t(lang, "tunnelInbound")}</span>
              <span className="row-status">
                {t(lang, "socksLabel")}: {settings.mixedPort ? settings.mixedPort : t(lang, "inboundAuto")}
              </span>
              <ChevronRight className="chevron h-4 w-4" />
            </button>
          </section>
          <section className="setting glass routing-ua">
            <div className="mb-2 text-sm font-semibold">{t(lang, "subscriptionUa")}</div>
            <GlassSelect
              wide
              ariaLabel={t(lang, "subscriptionUa")}
              value={settings.subscriptionUserAgent}
              onChange={(subscriptionUserAgent) => void patch({ subscriptionUserAgent: subscriptionUserAgent as Settings["subscriptionUserAgent"] })}
              options={[
                { value: "auto", label: t(lang, "uaAuto") },
                { value: "chrome", label: t(lang, "uaChrome") },
                { value: "edge", label: t(lang, "uaEdge") },
                { value: "firefox", label: t(lang, "uaFirefox") },
                { value: "happ", label: t(lang, "uaHapp") },
                { value: "fluxtun", label: t(lang, "uaFluxTun").replace("{version}", appVersion) },
                { value: "custom", label: t(lang, "uaCustom") },
              ]}
            />
            {settings.subscriptionUserAgent === "custom" ? (
              <input
                className="search mt-2"
                value={settings.subscriptionUserAgentCustom}
                placeholder={t(lang, "uaCustomPlaceholder")}
                spellCheck={false}
                onChange={(event) => void patch({ subscriptionUserAgentCustom: event.target.value })}
              />
            ) : null}
          </section>
          <AutopilotSection />
          {hwid ? (
            <div className="glass hwid-row">
              <DeviceHwidRow
                label={t(lang, "deviceHwidLabel")}
                value={hwid}
                copied={hwidCopied}
                onCopy={async () => {
                  await navigator.clipboard.writeText(hwid);
                  setHwidCopied(true);
                  pushToast(t(lang, "supportCopied"));
                  window.setTimeout(() => setHwidCopied(false), 2000);
                }}
              />
            </div>
          ) : null}
          </>
        ) : null}
        {panel === "rules" ? <RulesPanel onBack={() => setPanel("home")} /> : null}
        {panel === "apps" ? <AppsPanel onBack={() => setPanel("home")} /> : null}
        {panel === "inbound" ? <InboundPanel onBack={() => setPanel("home")} /> : null}
        </motion.div>
        </AnimatePresence>
      </div>
    </div>
  );
}

function DeviceHwidRow({
  label,
  value,
  copied,
  onCopy,
}: {
  label: string;
  value: string;
  copied: boolean;
  onCopy: () => void;
}) {
  return (
    <div className="flex min-w-0 flex-1 items-center gap-2">
      <span className="shrink-0 text-xs" style={{ color: "var(--faint)" }}>
        {label}
      </span>
      <span className="min-w-0 flex-1 truncate font-mono text-xs text-white/75 select-all tabular-nums">{value}</span>
      <button type="button" className="icon-btn shrink-0" aria-label={label} onClick={onCopy}>
        {copied ? <Check className="h-4 w-4 text-emerald-400" strokeWidth={2} /> : <Copy className="h-4 w-4" strokeWidth={1.8} />}
      </button>
    </div>
  );
}

function Back({ label, onBack }: { label: string; onBack: () => void }) {
  return (
    <button type="button" className="back-row" onClick={onBack}>
      <ChevronRight className="chevron back-chev h-4 w-4" />
      {label}
    </button>
  );
}

function RulesPanel({ onBack }: { onBack: () => void }) {
  const settings = useApp((store) => store.state.settings);
  const patch = useApp((store) => store.patchSettings);
  const lang = settings.language;
  const [draft, setDraft] = useState(settings.directExceptions);
  useEffect(() => setDraft(settings.directExceptions), [settings.directExceptions]);

  return (
    <>
      <Back label={t(lang, "back")} onBack={onBack} />
      <section className="setting glass">
        <Switch label={t(lang, "bypassRu")} on={settings.bypassRu} onChange={(bypassRu) => void patch({ bypassRu })} />
        <p>{t(lang, "bypassHint")}</p>
      </section>
      <section className="setting glass">
        <div className="mb-2 text-sm font-semibold">{t(lang, "exceptions")}</div>
        <p>{t(lang, "exceptionsHint")}</p>
        <textarea className="rules" value={draft} spellCheck={false} placeholder={t(lang, "exceptionsPlaceholder")} onChange={(event) => setDraft(event.target.value)} />
        <div className="flex items-center justify-between gap-3">
          <span className="text-xs" style={{ color: "var(--faint)" }}>{t(lang, "rulesLive")}</span>
          <button className="primary" onClick={() => void patch({ directExceptions: draft })}>{t(lang, "applyRules")}</button>
        </div>
      </section>
    </>
  );
}

function lines(value: string): string[] {
  return value.split(/\r?\n/).map((item) => item.trim()).filter(Boolean);
}

function AppsPanel({ onBack }: { onBack: () => void }) {
  const settings = useApp((store) => store.state.settings);
  const patch = useApp((store) => store.patchSettings);
  const pushToast = useApp((store) => store.pushToast);
  const lang = settings.language;
  const [name, setName] = useState("");
  const [mode, setMode] = useState<"direct" | "proxy">("direct");
  const [busy, setBusy] = useState(false);
  const [runningOpen, setRunningOpen] = useState(false);
  const [running, setRunning] = useState<string[]>([]);
  const direct = lines(settings.directApps);
  const proxy = lines(settings.proxyApps);

  function save(nextDirect: string[], nextProxy: string[]) {
    void patch({ directApps: nextDirect.join("\n"), proxyApps: nextProxy.join("\n") });
  }

  async function add(raw: string) {
    const input = raw.trim();
    if (!input || busy) return;
    setBusy(true);
    try {
      const exe = await api.validateAppExecutable(input);
      if (!exe) return;
      const without = (list: string[]) => list.filter((item) => item.toLowerCase() !== exe.toLowerCase());
      if (mode === "direct") save([...without(direct), exe], without(proxy));
      else save(without(direct), [...without(proxy), exe]);
      setName("");
      setRunningOpen(false);
    } catch (error) {
      const text = error instanceof Error ? error.message : String(error);
      pushToast(text.replace(/^Error:\s*/i, ""), "error");
    } finally {
      setBusy(false);
    }
  }

  async function browse() {
    if (busy) return;
    setBusy(true);
    let picked = "";
    try {
      picked = await api.browseAppExecutable();
    } catch (error) {
      const text = error instanceof Error ? error.message : String(error);
      pushToast(text.replace(/^Error:\s*/i, ""), "error");
    } finally {
      setBusy(false);
    }
    if (picked) await add(picked);
  }

  async function showRunning() {
    if (busy) return;
    if (runningOpen) {
      setRunningOpen(false);
      return;
    }
    setBusy(true);
    try {
      setRunning(await api.listRunningExecutables());
      setRunningOpen(true);
    } catch (error) {
      const text = error instanceof Error ? error.message : String(error);
      pushToast(text.replace(/^Error:\s*/i, ""), "error");
    } finally {
      setBusy(false);
    }
  }

  const rows = [
    ...direct.map((exe) => ({ exe, mode: "direct" as const })),
    ...proxy.map((exe) => ({ exe, mode: "proxy" as const })),
  ];

  return (
    <>
      <Back label={t(lang, "back")} onBack={onBack} />
      <section className="setting glass">
        <div className="mb-2 text-sm font-semibold">{t(lang, "tunnelApps")}</div>
        <p>{t(lang, "tunnelAppsHint")}</p>
        <div className="app-add">
          <div className="seg">
            <button type="button" className={mode === "direct" ? "active" : ""} onClick={() => setMode("direct")}>{t(lang, "appDirect")}</button>
            <button type="button" className={mode === "proxy" ? "active" : ""} onClick={() => setMode("proxy")}>{t(lang, "appProxy")}</button>
          </div>
          <input className="search" value={name} placeholder={t(lang, "appPlaceholder")} onChange={(event) => setName(event.target.value)} onKeyDown={(event) => { if (event.key === "Enter") void add(name); }} />
          <div className="flex gap-2">
            <button type="button" className="secondary" disabled={busy} onClick={() => void browse()}>{t(lang, "appBrowse")}</button>
            <button type="button" className="secondary" disabled={busy} onClick={() => void showRunning()}>{t(lang, "appRunning")}</button>
            <button type="button" className="primary" disabled={busy} onClick={() => void add(name)}>{t(lang, "appAdd")}</button>
          </div>
          {runningOpen ? (
            <div className="app-running">
              {running.length === 0 ? <p>{t(lang, "appRunningEmpty")}</p> : running.map((exe) => (
                <button key={exe} type="button" className="app-running-item" onClick={() => void add(exe)}>{exe}</button>
              ))}
            </div>
          ) : null}
        </div>
        {rows.length === 0 ? <p>{t(lang, "appEmpty")}</p> : (
          <div className="app-list">
            {rows.map((row) => (
              <div key={`${row.mode}:${row.exe}`} className="app-row">
                <span className="truncate">{row.exe}</span>
                <em>{row.mode === "direct" ? t(lang, "appDirect") : t(lang, "appProxy")}</em>
                <button
                  type="button"
                  className="icon-btn danger"
                  onClick={() => {
                    if (row.mode === "direct") save(direct.filter((item) => item !== row.exe), proxy);
                    else save(direct, proxy.filter((item) => item !== row.exe));
                  }}
                >
                  {t(lang, "delete")}
                </button>
              </div>
            ))}
          </div>
        )}
      </section>
    </>
  );
}

function InboundPanel({ onBack }: { onBack: () => void }) {
  const settings = useApp((store) => store.state.settings);
  const patch = useApp((store) => store.patchSettings);
  const lang = settings.language;
  const [draft, setDraft] = useState(settings.mixedPort ? String(settings.mixedPort) : "");
  const port = Number(draft);
  const valid = Number.isInteger(port) && port >= 1 && port <= 65535;

  return (
    <>
      <Back label={t(lang, "back")} onBack={onBack} />
      <section className="setting glass">
        <div className="mb-2 text-sm font-semibold">{t(lang, "tunnelInbound")}</div>
        <p>{t(lang, "inboundHint")}</p>
        <label className="mt-2 block text-xs" style={{ color: "var(--muted)" }}>{t(lang, "inboundPort")}</label>
        <input className="search mt-1" inputMode="numeric" value={draft} placeholder="10808" onChange={(event) => setDraft(event.target.value.replace(/[^\d]/g, "").slice(0, 5))} />
        <div className="mt-3 flex gap-2">
          <button type="button" className="secondary" onClick={() => { setDraft(""); void patch({ mixedPort: 0 }); }}>{t(lang, "inboundAuto")}</button>
          <button type="button" className="primary" disabled={!valid} onClick={() => void patch({ mixedPort: port })}>{t(lang, "applyRules")}</button>
        </div>
      </section>
    </>
  );
}
