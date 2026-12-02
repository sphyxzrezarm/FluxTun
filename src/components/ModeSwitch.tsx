import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function ModeSwitch() {
  const mode = useApp((store) => store.state.settings.mode);
  const setMode = useApp((store) => store.setMode);
  const lang = useApp((store) => store.state.settings.language);
  const busy = useApp((store) => store.state.connection.status === "connecting");
  return (
    <div className="mode-switch" role="tablist">
      {(["system", "tun"] as const).map((item) => (
        <button
          key={item}
          role="tab"
          aria-selected={mode === item}
          className={mode === item ? "active" : ""}
          disabled={busy}
          onClick={() => void setMode(item)}
        >
          {item === "system" ? t(lang, "modeSystem") : t(lang, "modeTun")}
        </button>
      ))}
    </div>
  );
}
