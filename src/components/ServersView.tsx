import { ExpireBanner } from "./ExpireBanner";
import { ServerList } from "./ServerList";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function ServersView() {
  const lang = useApp((store) => store.state.settings.language);
  const setImport = useApp((store) => store.setImport);
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between gap-3 px-4 pb-2">
        <div className="text-[24px] font-bold leading-[1.2] tracking-[-0.025em]">{t(lang, "allServers")}</div>
        <button type="button" className="glass-pill h-9 px-4 text-[13px] font-medium" onClick={() => setImport(true)}>
          {t(lang, "addConfiguration")}
        </button>
      </div>
      <div className="px-4 pb-2">
        <ExpireBanner />
      </div>
      <ServerList />
    </div>
  );
}
