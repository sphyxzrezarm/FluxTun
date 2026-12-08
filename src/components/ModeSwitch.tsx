import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function ModeSwitch() {
  const mode = useApp((store) => store.state.settings.mode);
  const setMode = useApp((store) => store.setMode);
  const lang = useApp((store) => store.state.settings.language);
  const theme = useApp((store) => store.state.settings.theme);
  const busy = useApp((store) => store.state.connection.status === "connecting");
  const light = theme === "light";
  return (
    <div
      className="mode-switch glass-segmented-track relative grid grid-cols-2 items-center h-10 p-1 rounded-full overflow-hidden"
      role="tablist"
      data-mode={mode}
    >
      <span aria-hidden className="mode-switch-thumb glass-segmented-thumb" />
      {(["system", "tun"] as const).map((item) => {
        const active = mode === item;
        return (
          <button
            key={item}
            role="tab"
            aria-selected={active}
            className={`relative z-10 h-full text-[13.5px] font-semibold transition-colors duration-200${active ? ` active ${light ? "text-slate-900" : "text-white"}` : ""}`}
            disabled={busy}
            onClick={() => void setMode(item)}
          >
            {item === "system" ? t(lang, "modeSystem") : t(lang, "modeTun")}
          </button>
        );
      })}
    </div>
  );
}
