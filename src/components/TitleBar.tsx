import { BrandMark } from "./BrandMark";
import { CoreEngineBadge } from "./CoreEngineBadge";
import { CloseIcon, MinusIcon } from "./Icons";
import { activeCoreEngine } from "../lib/coreEngine";
import { t } from "../lib/i18n";
import { windowAction } from "../lib/window";
import { useApp } from "../store/useApp";

export function TitleBar() {
  const state = useApp((store) => store.state);
  const lang = state.settings.language;
  const liveCore = activeCoreEngine(state.connection);
  return (
    <header className="titlebar h-9 shrink-0">
      <div className="titlebar-drag" data-tauri-drag-region>
        <BrandMark size={18} className="shrink-0" />
        <span className="brand" data-tauri-drag-region>FluxTun</span>
      </div>
      <div className="titlebar-trail shrink-0 flex items-center gap-1.5">
        <span className="titlebar-role">{state.connection.isAdmin ? t(lang, "adminBadge") : t(lang, "userBadge")}</span>
        {liveCore ? <CoreEngineBadge lang={lang} engine={liveCore} /> : null}
        <div className="titlebar-win flex">
          <button className="win-btn w-8 h-8 rounded-lg inline-flex items-center justify-center p-0 leading-none select-none" aria-label="Minimize" onClick={() => void windowAction("minimize")}>
            <MinusIcon width={16} height={16} />
          </button>
          <button className="win-btn close w-8 h-8 rounded-lg inline-flex items-center justify-center p-0 leading-none select-none" aria-label="Close" onClick={() => void windowAction("close")}>
            <CloseIcon width={16} height={16} />
          </button>
        </div>
      </div>
    </header>
  );
}