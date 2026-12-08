import { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertTriangle, Loader2 } from "lucide-react";
import { invoke } from "../lib/api";
import { useApp } from "../store/useApp";
import type { ConflictingApp } from "../types";

export function ConflictWarningModal({ apps, onDismiss }: { apps: ConflictingApp[] | null; onDismiss: () => void }) {
  const lang = useApp((store) => store.state.settings.language);
  const mono = useApp((store) => store.state.settings.theme === "monochrome");
  const [closing, setClosing] = useState(false);
  const open = Boolean(apps && apps.length > 0);
  const ru = lang === "ru";

  async function closeAll() {
    if (!apps || closing) return;
    setClosing(true);
    try {
      await invoke("kill_conflicting_apps", { processNames: apps.map((app) => app.processName) });
    } catch {
    }
    setClosing(false);
    onDismiss();
  }

  function dismiss() {
    if (closing) return;
    onDismiss();
  }

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          className="dialog-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.18 }}
        >
          <motion.div
            className="dialog"
            style={{ width: "min(392px, calc(100% - 36px))" }}
            initial={{ y: 16, scale: 0.98, opacity: 0 }}
            animate={{ y: 0, scale: 1, opacity: 1 }}
            exit={{ y: 12, scale: 0.98, opacity: 0 }}
            transition={{ duration: 0.2 }}
          >
            <div className="flex flex-col items-center text-center">
              <div
                className="flex h-12 w-12 items-center justify-center rounded-full"
                style={{ background: mono ? "rgba(255, 255, 255, 0.1)" : "rgba(251, 191, 36, 0.16)" }}
              >
                <AlertTriangle className="h-6 w-6" style={{ color: mono ? "#e5e5e5" : "#f59e0b" }} strokeWidth={2} />
              </div>
              <h2 className="mt-3 text-[17px] font-semibold leading-[1.3] tracking-[-0.015em]">
                {ru ? "Обнаружено конфликтующее ПО" : "Conflicting software detected"}
              </h2>
              <p className="mt-1.5 text-[12.5px] leading-[1.45] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>
                {ru
                  ? "Следующие программы могут мешать работе подключения и перехватывать сетевой трафик:"
                  : "The following apps may interfere with the connection and intercept network traffic:"}
              </p>
            </div>

            <div
              className="mt-4 overflow-y-auto rounded-[14px] border"
              style={{ maxHeight: 216, borderColor: "var(--stroke)", background: "var(--glass)" }}
            >
              <div className="divide-y divide-[var(--stroke)]">
                {apps?.map((app) => (
                  <div key={app.processName} className="flex items-center justify-between gap-3 px-3.5 py-2.5">
                    <span className="truncate text-[13px] font-medium leading-[1.35]">{app.name}</span>
                    <span className="shrink-0 text-[11px] leading-[1.35]" style={{ color: "var(--muted)" }}>
                      {app.processName}
                    </span>
                  </div>
                ))}
              </div>
            </div>

            <div className="mt-4 flex gap-2">
              <button className="glass-pill flex-1 h-11 px-6 text-[14px] font-semibold" onClick={dismiss} disabled={closing}>
                {ru ? "Игнорировать" : "Ignore"}
              </button>
              <button className="glass-prominent flex flex-1 h-11 items-center justify-center gap-2 text-[14px] font-semibold" onClick={() => void closeAll()} disabled={closing}>
                {closing ? <Loader2 className="h-4 w-4 animate-spin" /> : null}
                <span>{ru ? "Закрыть всё" : "Close all"}</span>
              </button>
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
