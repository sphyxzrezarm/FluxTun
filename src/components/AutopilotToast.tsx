import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useState } from "react";
import { onEvent, invoke } from "../lib/api";
import { useApp } from "../store/useApp";
import { t } from "../lib/i18n";

interface Detect {
  id: string;
  domain: string;
}

/// Liquid Glass bottom toast for `autopilot-detect` / `autopilot-healed`.
///
/// `autopilot-detect` shows a two-button glass pill and asks the user whether
/// to route the domain through the proxy. `autopilot-healed` shows a short
/// confirmation that fades after a few seconds.
export function AutopilotToast() {
  const lang = useApp((store) => store.state.settings.language);
  const [queue, setQueue] = useState<Detect[]>([]);
  const [healed, setHealed] = useState<{ id: string; domain: string } | null>(null);
  const current = queue[0];

  useEffect(() => {
    const offDetect = onEvent<{ domain: string }>("autopilot-detect", (payload) => {
      if (!payload?.domain) return;
      setQueue((prev) =>
        prev.some((item) => item.domain === payload.domain)
          ? prev
          : [...prev, { id: `${Date.now()}-${payload.domain}`, domain: payload.domain }],
      );
    });
    const offHealed = onEvent<{ domain: string; auto?: boolean }>("autopilot-healed", (payload) => {
      if (!payload?.domain) return;
      setHealed({ id: `${Date.now()}-${payload.domain}`, domain: payload.domain });
    });
    return () => {
      offDetect?.();
      offHealed?.();
    };
  }, []);

  useEffect(() => {
    if (!healed) return;
    const timer = window.setTimeout(() => setHealed(null), 4200);
    return () => window.clearTimeout(timer);
  }, [healed]);

  async function accept(domain: string) {
    try {
      await invoke("autopilot_accept_domain", { domain });
    } catch {
      /* the backend already logs and the toast just dismisses */
    }
    setQueue((prev) => prev.filter((item) => item.domain !== domain));
  }

  function dismiss(domain: string) {
    setQueue((prev) => prev.filter((item) => item.domain !== domain));
  }

  return (
    <div className="autopilot-toast-wrap" aria-live="polite">
      <AnimatePresence>
        {current && (
          <motion.div
            key={current.id}
            className="autopilot-toast glass-prominent"
            initial={{ opacity: 0, y: 24, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 18, scale: 0.97 }}
            transition={{ duration: 0.22, ease: [0.22, 0.65, 0.27, 1] }}
          >
            <div className="autopilot-toast-body">
              <span className="autopilot-toast-dot" aria-hidden />
              <span className="autopilot-toast-text">
                {t(lang, "autopilotToastTitle").replace("{domain}", current.domain)}
              </span>
            </div>
            <div className="autopilot-toast-actions">
              <button
                type="button"
                className="glass-prominent autopilot-toast-accept"
                onClick={() => accept(current.domain)}
              >
                {t(lang, "autopilotRouteViaVpn")}
              </button>
              <button
                type="button"
                className="glass-pill autopilot-toast-dismiss"
                onClick={() => dismiss(current.domain)}
              >
                {t(lang, "autopilotDismiss")}
              </button>
            </div>
          </motion.div>
        )}
        {!current && healed && (
          <motion.div
            key={healed.id}
            className="autopilot-toast autopilot-toast-healed glass-pill"
            initial={{ opacity: 0, y: 20 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 16 }}
            transition={{ duration: 0.2 }}
          >
            <span className="autopilot-toast-dot autopilot-toast-dot-ok" aria-hidden />
            <span className="autopilot-toast-text">
              {t(lang, "autopilotHealed").replace("{domain}", healed.domain)}
            </span>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
