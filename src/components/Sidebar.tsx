import { Coffee, Plus } from "lucide-react";
import { HomeIcon, LogsIcon, RouteIcon, ServersIcon, SettingsIcon } from "./Icons";
import { ModeSwitch } from "./ModeSwitch";
import { QrButton } from "./QrButton";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";
import type { Tab } from "../types";

const items: Array<{ id: Tab; icon: typeof HomeIcon; label: "navHome" | "navServers" | "navRouting" | "navLogs" | "settings" }> = [
  { id: "home", icon: HomeIcon, label: "navHome" },
  { id: "servers", icon: ServersIcon, label: "navServers" },
  { id: "routing", icon: RouteIcon, label: "navRouting" },
  { id: "logs", icon: LogsIcon, label: "navLogs" },
  { id: "settings", icon: SettingsIcon, label: "settings" },
];

export function Sidebar() {
  const tab = useApp((store) => store.tab);
  const setTab = useApp((store) => store.setTab);
  const state = useApp((store) => store.state);
  const setImport = useApp((store) => store.setImport);
  const setSupport = useApp((store) => store.setSupport);
  const lang = state.settings.language;
  const connected = state.connection.status === "connected";
  const connecting = state.connection.status === "connecting";
  const statusText = connected
    ? t(lang, "badgeOn")
    : connecting
      ? t(lang, "statusConnecting")
      : t(lang, "badgeOff");
  return (
    <aside className="sidebar no-scrollbar w-[230px] shrink-0 h-full flex flex-col justify-between p-4">
      <div className={`side-status shrink-0 ${connected ? "on" : ""}`}>
        <span className={connected ? "side-status-dot on" : "side-status-dot"} aria-hidden />
        <span className="min-w-0 truncate text-[12.5px] font-medium" style={{ fontVariantNumeric: "tabular-nums" }}>{statusText}</span>
      </div>
      <nav className="side-nav side-nav-top no-scrollbar space-y-1 flex-1 overflow-y-auto min-h-0">
        <div className="px-1 pb-1 text-[11px] font-semibold uppercase tracking-[0.02em]" style={{ color: "var(--muted)", opacity: 0.7 }}>
          {lang === "ru" ? "????" : "Menu"}
        </div>
        {items.map((item) => {
          const Icon = item.icon;
          return (
            <button key={item.id} className={tab === item.id ? "active" : ""} onClick={() => setTab(item.id)}>
              <Icon width={18} height={18} />
              <span>{t(lang, item.label)}</span>
              {item.id === "servers" ? <em>{state.servers.filter((server) => !server.info && !server.isDivider).length}</em> : null}
            </button>
          );
        })}
      </nav>
      <div className="side-foot shrink-0 pt-3" style={{ borderTop: "1px solid var(--border)" }}>
        <ModeSwitch />
        <div className="flex items-center gap-2">
          <button className="import-btn h-9 min-w-0 flex-1 rounded-[12px] px-3 text-[13px] font-medium" onClick={() => setImport(true)}>
            <Plus className="h-3.5 w-3.5 shrink-0" strokeWidth={2} />
            <span className="truncate">{t(lang, "addShort")}</span>
          </button>
          <QrButton />
          <button type="button" className="icon-btn h-9 w-9 shrink-0 rounded-[12px] flex items-center justify-center" onClick={() => setSupport(true)} aria-label={t(lang, "supportProject")} title={t(lang, "supportProject")}>
            <Coffee className="h-4 w-4" strokeWidth={1.8} />
          </button>
        </div>
        <div className="side-version tabular-nums px-1" title={`FluxTun v${state.appVersion}`}>
          v{state.appVersion}
        </div>
      </div>
    </aside>
  );
}
