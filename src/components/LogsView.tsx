import { useEffect, useRef } from "react";
import { CoreEngineBadge } from "./CoreEngineBadge";
import { activeCoreEngine } from "../lib/coreEngine";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function LogsView() {
  const logs = useApp((store) => store.logs);
  const clearLogs = useApp((store) => store.clearLogs);
  const state = useApp((store) => store.state);
  const lang = state.settings.language;
  const liveCore = activeCoreEngine(state.connection);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const node = ref.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [logs]);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex items-center justify-between gap-3 px-4 pb-2">
        <div className="flex min-w-0 items-center gap-2">
          <strong className="truncate">{t(lang, "logs")}</strong>
          {liveCore ? <CoreEngineBadge lang={lang} engine={liveCore} /> : null}
        </div>
        <button className="text-btn" onClick={() => void clearLogs()}>{t(lang, "clear")}</button>
      </div>
      <div className="logs glass" ref={ref}>
        {logs.length === 0 ? <span style={{ color: "var(--muted)" }}>{t(lang, "emptyLogs")}</span> : logs.map((line, index) => (
          <div key={`${index}-${line.slice(0, 12)}`} className={tone(line)}>{line}</div>
        ))}
      </div>
    </div>
  );
}

function tone(line: string) {
  const lower = line.toLowerCase();
  if (lower.includes("error") || lower.includes("fatal") || lower.includes("panic")) return "bad";
  if (lower.includes("warn")) return "warn";
  return "";
}
