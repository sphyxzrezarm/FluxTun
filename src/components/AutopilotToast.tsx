import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useState } from "react";
import { onEvent, invoke } from "../lib/api";
import { useApp } from "../store/useApp";

interface Detect {
  id: string;
  domain: string;
}

const copy = {
  ru: {
    detect: (domain: string) => `Похоже, ТСПУ блокирует ${domain}`,
    route: "Пустить через VPN",
    dismiss: "Закрыть",
    healed: (domain: string) => `Автопилот: ${domain} переведён через VPN`,
  },
  en: {
    detect: (domain: string) => `DPI blocking may be affecting ${domain}`,
    route: "Route via VPN",
    dismiss: "Dismiss",
    healed: (domain: string) => `Autopilot: ${domain} is now routed via VPN`,
  },
};

export function AutopilotToast() {
  const lang = useApp((store) => store.state.settings.language);
  const text = copy[lang];
  const [queue, setQueue] = useState<Detect[]>([]);
  const [healed, setHealed] = useState<{ id: string; domain: string } | null>(null);
  const current = queue[0];

  useEffect(() => {
    let active = true;
    const unlisten: Array<() => void> = [];
    void onEvent<{ domain: string }>("autopilot-detect", (payload) => {
      if (!active || !payload?.domain) return;
      setQueue((prev) =>
        prev.some((item) => item.domain === payload.domain)
          ? prev
          : [...prev, { id: `${Date.now()}-${payload.domain}`, domain: payload.domain }],
      );
    }).then((off) => {
      if (active) unlisten.push(off);
      else off();
    });
    void onEvent<{ domain: string; auto?: boolean }>("autopilot-healed", (payload) => {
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

  async function accept(domain: string) {
    try {
      await invoke("autopilot_accept_domain", { domain });
    } finally {
      setQueue((prev) => prev.filter((item) => item.domain !== domain));
    }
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
              <span className="autopilot-toast-text">{text.detect(current.domain)}</span>
            </div>
            <div className="autopilot-toast-actions">
              <button
                type="button"
                className="glass-prominent autopilot-toast-accept"
                onClick={() => void accept(current.domain)}
              >
                {text.route}
              </button>
              <button
                type="button"
                className="glass-pill autopilot-toast-dismiss"
                onClick={() => dismiss(current.domain)}
              >
                {text.dismiss}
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
            <span className="autopilot-toast-text">{text.healed(healed.domain)}</span>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
