import type { ComponentType } from "react";
import { Coffee, Plus, Settings } from "lucide-react";
import { AppVersion } from "./AppVersion";
import { HomeIcon, LogsIcon, RouteIcon, ServersIcon, TelegramIcon } from "./Icons";
import { api } from "../lib/api";
import { ModeSwitch } from "./ModeSwitch";
import { QrButton } from "./QrButton";
import { t } from "../lib/i18n";
import { formatAppVersion } from "../lib/version";
import { useApp } from "../store/useApp";
import type { Tab } from "../types";

const items: Array<{ id: Tab; icon: ComponentType<{ className?: string; strokeWidth?: number }>; label: "navHome" | "navServers" | "navRouting" | "navLogs" | "settings" }> = [
  { id: "home", icon: HomeIcon, label: "navHome" },
  { id: "servers", icon: ServersIcon, label: "navServers" },
  { id: "routing", icon: RouteIcon, label: "navRouting" },
  { id: "logs", icon: LogsIcon, label: "navLogs" },
  { id: "settings", icon: Settings, label: "settings" },
];

export function Sidebar() {
  const tab = useApp((store) => store.tab);
  const setTab = useApp((store) => store.setTab);
  const state = useApp((store) => store.state);
  const setImport = useApp((store) => store.setImport);
  const setSupport = useApp((store) => store.setSupport);
  const isBeta = useApp((store) => store.isBeta);
  const lang = state.settings.language;
  const inactiveIcon = state.settings.theme === "light" ? "text-slate-600" : "text-neutral-300";
  const connected = state.connection.status === "connected";
  const connecting = state.connection.status === "connecting";
  const statusText = connected
    ? t(lang, "badgeOn")
    : connecting
      ? t(lang, "statusConnecting")
      : t(lang, "badgeOff");
  const serverCount = state.servers.filter((server) => !server.info && !server.isDivider).length;
  const serverBadge = serverCount > 999 ? "999+" : String(serverCount);
  return (
    <aside className="sidebar no-scrollbar w-[258px] shrink-0 h-full flex flex-col p-3">
      <div className={`side-status shrink-0 ${connected ? "on" : ""}`}>
        <span className={connected ? "side-status-dot on" : "side-status-dot"} aria-hidden />
        <span className="min-w-0 truncate text-[12.5px] font-medium" style={{ fontVariantNumeric: "tabular-nums" }}>{statusText}</span>
      </div>
      <nav className="side-nav side-nav-top no-scrollbar overflow-hidden min-h-0">
        <div className="px-1 pb-1.5 text-[11px] font-semibold uppercase tracking-[0.02em]" style={{ color: "var(--muted)", opacity: 0.7 }}>
          {lang === "ru" ? "Меню" : "Menu"}
        </div>
        <div className="space-y-0.5">
          {items.map((item) => {
            const Icon = item.icon;
            return (
              <button key={item.id} className={`overflow-hidden gap-2 px-3${tab === item.id ? " active" : ""}`} onClick={() => setTab(item.id)}>
                <Icon className={`w-[18px] h-[18px] shrink-0 ${tab === item.id ? "" : inactiveIcon}`} strokeWidth={2} />
                <span className="flex-1 min-w-0 truncate text-left">{t(lang, item.label)}</span>
                {item.id === "servers" ? (
                  <em className="shrink-0 px-1.5 min-w-[20px] h-5 rounded-full inline-flex items-center justify-center text-[11px] font-semibold tabular-nums leading-none">
                    {serverBadge}
                  </em>
                ) : null}
              </button>
            );
          })}
        </div>
      </nav>
      <div className="side-foot shrink-0 mt-5 space-y-2" style={{ borderTop: "1px solid var(--border)" }}>
        <ModeSwitch />
        <div className="flex items-center gap-2">
          <button className="import-btn glass-pill h-10 px-4 text-[13.5px] font-semibold flex-1 whitespace-nowrap flex items-center justify-center gap-1.5" onClick={() => setImport(true)}>
            <Plus className="h-3.5 w-3.5 shrink-0" strokeWidth={2} />
            <span className="truncate">{t(lang, "addShort")}</span>
          </button>
          <QrButton className="glass-pill w-10 h-10 shrink-0 !rounded-full" />
        </div>
        <button type="button" className="support-btn glass-pill w-full h-10 px-4 text-[13.5px] font-semibold whitespace-nowrap flex items-center justify-center gap-1.5" onClick={() => setSupport(true)}>
          <Coffee className="h-4 w-4 shrink-0" strokeWidth={1.8} />
          <span className="min-w-0 truncate">{t(lang, "supportProject")}</span>
        </button>
      </div>
      <div className="side-version tabular-nums" title={`FluxTun ${formatAppVersion(state.appVersion, isBeta)}`}>
        <span className="icon-tip">
          <button
            type="button"
            className="telegram-icon-btn"
            aria-label={t(lang, "telegramDev")}
            onClick={() => void api.openExternal("https://t.me/sphyx_dev")}
          >
            <TelegramIcon width={13} height={13} />
          </button>
          <span className="bubble" role="tooltip">{t(lang, "telegramDev")}</span>
        </span>
        <AppVersion version={state.appVersion} isBeta={isBeta} />
      </div>
    </aside>
  );
}
