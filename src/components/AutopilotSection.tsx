import { useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import { Switch } from "./Switch";
import { invoke } from "../lib/api";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

interface AutopilotState {
  smartAutopilot: boolean;
  autopilotAutoAdd: boolean;
  autopilotOfflineDetect: boolean;
  learnedProxyDomains: string[];
}

export function AutopilotSection() {
  const lang = useApp((store) => store.state.settings.language);
  const pushToast = useApp((store) => store.pushToast);
  const [state, setState] = useState<AutopilotState>({
    smartAutopilot: true,
    autopilotAutoAdd: false,
    autopilotOfflineDetect: true,
    learnedProxyDomains: [],
  });
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const snapshot = await invoke<AutopilotState>("autopilot_get");
        if (!cancelled && snapshot) setState(snapshot);
      } catch {
        return;
      } finally {
        if (!cancelled) setLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  async function patch(next: Partial<AutopilotState>) {
    const merged = { ...state, ...next };
    setState(merged);
    try {
      const snapshot = await invoke<AutopilotState>("autopilot_set", {
        smartAutopilot: merged.smartAutopilot,
        autopilotAutoAdd: merged.autopilotAutoAdd,
        autopilotOfflineDetect: merged.autopilotOfflineDetect,
      });
      if (snapshot) setState(snapshot);
    } catch (err) {
      pushToast(String(err || t(lang, "autopilotError")), "error");
    }
  }

  async function removeDomain(domain: string) {
    try {
      const snapshot = await invoke<AutopilotState>("autopilot_forget_domain", { domain });
      if (snapshot) setState(snapshot);
    } catch (err) {
      pushToast(String(err || t(lang, "autopilotError")), "error");
    }
  }

  async function clearAll() {
    try {
      const snapshot = await invoke<AutopilotState>("autopilot_clear_learned");
      if (snapshot) setState(snapshot);
    } catch (err) {
      pushToast(String(err || t(lang, "autopilotError")), "error");
    }
  }

  return (
    <section className="autopilot-section" aria-busy={loading}>
      <header className="autopilot-section-header">
        <h3>{t(lang, "autopilotTitle")}</h3>
        <p>{t(lang, "autopilotHint")}</p>
      </header>
      <div className="autopilot-toggles">
        <Switch
          label={t(lang, "autopilotEnable")}
          on={state.smartAutopilot}
          onChange={(value) => void patch({ smartAutopilot: value })}
        />
        <Switch
          label={t(lang, "autopilotAutoAdd")}
          on={state.autopilotAutoAdd}
          onChange={(value) => void patch({ autopilotAutoAdd: value })}
        />
        <Switch
          label={t(lang, "autopilotOfflineDetect")}
          on={state.autopilotOfflineDetect}
          onChange={(value) => void patch({ autopilotOfflineDetect: value })}
        />
      </div>
      <div className="autopilot-learned">
        <div className="autopilot-learned-header">
          <span>{t(lang, "autopilotLearned")}</span>
          {state.learnedProxyDomains.length > 0 && (
            <button type="button" className="glass-pill autopilot-clear-btn" onClick={() => void clearAll()}>
              {t(lang, "autopilotClear")}
            </button>
          )}
        </div>
        {state.learnedProxyDomains.length === 0 ? (
          <div className="autopilot-learned-empty">{t(lang, "autopilotEmpty")}</div>
        ) : (
          <ul className="autopilot-learned-list">
            {state.learnedProxyDomains.map((domain) => (
              <li key={domain} className="autopilot-learned-row">
                <span className="autopilot-learned-domain">{domain}</span>
                <button
                  type="button"
                  className="autopilot-learned-remove"
                  aria-label={t(lang, "autopilotRemove")}
                  onClick={() => void removeDomain(domain)}
                >
                  <Trash2 size={16} />
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </section>
  );
}
