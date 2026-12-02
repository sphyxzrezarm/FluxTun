import { ServerList } from "./ServerList";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function ServersView() {
  const lang = useApp((store) => store.state.settings.language);
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="px-4 pb-2 text-lg font-semibold">{t(lang, "allServers")}</div>
      <ServerList />
    </div>
  );
}
