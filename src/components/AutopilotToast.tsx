import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useState } from "react";
import { onEvent, invoke } from "../lib/api";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

interface Detect {
  id: string;
  domain: string;
  offline: boolean;
}

function withDomain(template: string, domain: string) {
  return template.replace("{domain}", domain);
}

export function AutopilotToast() {
  const lang = useApp((store) => store.state.settings.language);
  const connect = useApp((store) => store.connect);
  const [queue, setQueue] = useState<Detect[]>([]);
  const [healed, setHealed] = useState<{ id: string; domain: string } | null>(null);
  const current = queue[0];

  useEffect(() => {
    let active = true;
    const unlisten: Array<() => void> = [];
    void onEvent<{ domain: string; offline?: boolean }>("autopilot-detect", (payload) => {
      if (!active || !payload?.domain) return;
      setQueue((prev) =>
        prev.some((item) => item.domain === payload.domain)
          ? prev
          : [
              ...prev,
              {
                id: `${Date.now()}-${payload.domain}`,
                domain: payload.domain,
                offline: Boolean(payload.offline),
              },
            ],
      );
    }).then((off) => {
      if (active) unlisten.push(off);
      else off();
    });
    void onEvent<{ domain: string; auto?: boolean; offline?: boolean }>("autopilot-healed", (payload) => {
      if (!active || !payload?.domain) return;
      setHealed({ id: `${Date.now()}-${payload.domain}`, domain: payload.domain });
    }).then((off) => {
      if (active) unlisten.push(off);
      else off();
    });
    return () => {
      active = false;
      unlisten.forEach((off) => off());
    };
  }, []);

  useEffect(() => {
    if (!healed) return;
    const timer = window.setTimeout(() => setHealed(null), 4200);
    return () => window.clearTimeout(timer);
  }, [healed]);

  async function accept(domain: string, enableVpn: boolean) {
    try {
      await invoke("autopilot_accept_domain", { domain });
      if (enableVpn) await connect();
    } finally {
      setQueue((prev) => prev.filter((item) => item.domain !== domain));
    }
  }

  function dismiss(domain: string) {
    setQueue((prev) => prev.filter((item) => item.domain !== domain));
  }

  const detectText = current
    ? withDomain(
        t(lang, current.offline ? "autopilotOfflineDetectToast" : "autopilotDetect"),
        current.domain,
      )
    : "";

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
              <span className="autopilot-toast-text">{detectText}</span>
            </div>
            <div className="autopilot-toast-actions">
              {current.offline ? (
                <>
                  <button
                    type="button"
                    className="glass-prominent autopilot-toast-accept"
                    onClick={() => void accept(current.domain, true)}
                  >
                    {t(lang, "autopilotAddAndConnect")}
                  </button>
                  <button
                    type="button"
                    className="glass-pill autopilot-toast-dismiss"
                    onClick={() => void accept(current.domain, false)}
                  >
                    {t(lang, "autopilotAddOnly")}
                  </button>
                  <button
                    type="button"
                    className="glass-pill autopilot-toast-dismiss"
                    onClick={() => dismiss(current.domain)}
                  >
                    {t(lang, "autopilotDismiss")}
                  </button>
                </>
              ) : (
                <>
                  <button
                    type="button"
                    className="glass-prominent autopilot-toast-accept"
                    onClick={() => void accept(current.domain, false)}
                  >
                    {t(lang, "autopilotRoute")}
                  </button>
                  <button
                    type="button"
                    className="glass-pill autopilot-toast-dismiss"
                    onClick={() => dismiss(current.domain)}
                  >
                    {t(lang, "autopilotDismiss")}
                  </button>
                </>
              )}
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
            <span className="autopilot-toast-text">{withDomain(t(lang, "autopilotHealed"), healed.domain)}</span>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
