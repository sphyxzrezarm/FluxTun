import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function ModeSwitch() {
  const mode = useApp((store) => store.state.settings.mode);
  const setMode = useApp((store) => store.setMode);
  const lang = useApp((store) => store.state.settings.language);
  const busy = useApp((store) => store.state.connection.status === "connecting");
  return (
    <div className="mode-switch h-10 p-1 rounded-full" role="tablist">
      {(["system", "tun"] as const).map((item) => (
        <button
          key={item}
          role="tab"
          aria-selected={mode === item}
          className={`text-[13.5px] font-semibold tracking-[-0.01em]${mode === item ? " active" : ""}`}
          disabled={busy}
          onClick={() => void setMode(item)}
        >
          {item === "system" ? t(lang, "modeSystem") : t(lang, "modeTun")}
        </button>
      ))}
    </div>
  );
}
