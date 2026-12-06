import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function ModeSwitch() {
  const mode = useApp((store) => store.state.settings.mode);
  const setMode = useApp((store) => store.setMode);
  const lang = useApp((store) => store.state.settings.language);
  const busy = useApp((store) => store.state.connection.status === "connecting");
  return (
    <div
      className="mode-switch relative grid grid-cols-2 items-center h-10 p-1 rounded-full overflow-hidden"
      role="tablist"
      data-mode={mode}
    >
      <span
        aria-hidden
        className={`mode-switch-thumb absolute top-1 bottom-1 left-1 w-[calc(50%-4px)] rounded-full transition-transform duration-250 ease-[cubic-bezier(0.22,1,0.36,1)] shadow-sm ${
          mode === "tun" ? "translate-x-full" : "translate-x-0"
        }`}
      />
      {(["system", "tun"] as const).map((item) => (
        <button
          key={item}
          role="tab"
          aria-selected={mode === item}
          className={`relative z-10 h-full text-[13.5px] font-semibold transition-colors duration-200${mode === item ? " active" : ""}`}
          disabled={busy}
          onClick={() => void setMode(item)}
        >
          {item === "system" ? t(lang, "modeSystem") : t(lang, "modeTun")}
        </button>
      ))}
    </div>
  );
}
