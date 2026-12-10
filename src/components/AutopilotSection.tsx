import { useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import { Switch } from "./Switch";
import { invoke } from "../lib/api";
import { useApp } from "../store/useApp";

interface AutopilotState {
  smartAutopilot: boolean;
  autopilotAutoAdd: boolean;
  learnedProxyDomains: string[];
}

const copy = {
  ru: {
    title: "Автопилот анти-ТСПУ",
    hint: "Анализирует логи ядра и автоматически направляет заблокированные домены через VPN.",
    enable: "Обнаружение блокировок ТСПУ",
    autoAdd: "Автоматически добавлять сбойные домены без подтверждения",
    learned: "Маршруты, добавленные Автопилотом",
    clear: "Очистить всё",
    empty: "Автопилот ещё не добавил ни одного домена",
    remove: "Удалить",
    error: "Ошибка Автопилота",
  },
  en: {
    title: "Smart Anti-DPI Autopilot",
    hint: "Watches core logs and automatically routes blocked domains through the VPN.",
    enable: "Detect DPI / TSPU blocks",
    autoAdd: "Silently add failing domains without confirmation",
    learned: "Domains routed by the Autopilot",
    clear: "Clear all",
    empty: "The Autopilot has not added any domains yet",
    remove: "Remove",
    error: "Autopilot error",
  },
};

export function AutopilotSection() {
  const lang = useApp((store) => store.state.settings.language);
  const pushToast = useApp((store) => store.pushToast);
  const text = copy[lang];
  const [state, setState] = useState<AutopilotState>({
    smartAutopilot: true,
    autopilotAutoAdd: false,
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
        // Browser preview keeps the local defaults.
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
      });
      if (snapshot) setState(snapshot);
    } catch (err) {
      pushToast(String(err ?? text.error), "error");
    }
  }

  async function removeDomain(domain: string) {
    try {
      const snapshot = await invoke<AutopilotState>("autopilot_forget_domain", { domain });
      if (snapshot) setState(snapshot);
    } catch (err) {
      pushToast(String(err ?? text.error), "error");
    }
  }

  async function clearAll() {
    try {
      const snapshot = await invoke<AutopilotState>("autopilot_clear_learned");
      if (snapshot) setState(snapshot);
    } catch (err) {
      pushToast(String(err ?? text.error), "error");
    }
  }

  return (
    <section className="autopilot-section" aria-busy={loading}>
      <header className="autopilot-section-header">
        <h3>{text.title}</h3>
        <p>{text.hint}</p>
      </header>
      <div className="autopilot-toggles">
        <Switch
          label={text.enable}
          on={state.smartAutopilot}
          onChange={(value) => void patch({ smartAutopilot: value })}
        />
        <Switch
          label={text.autoAdd}
          on={state.autopilotAutoAdd}
          onChange={(value) => void patch({ autopilotAutoAdd: value })}
        />
      </div>
      <div className="autopilot-learned">
        <div className="autopilot-learned-header">
          <span>{text.learned}</span>
          {state.learnedProxyDomains.length > 0 && (
            <button type="button" className="glass-pill autopilot-clear-btn" onClick={() => void clearAll()}>
              {text.clear}
            </button>
          )}
        </div>
        {state.learnedProxyDomains.length === 0 ? (
          <div className="autopilot-learned-empty">{text.empty}</div>
        ) : (
          <ul className="autopilot-learned-list">
            {state.learnedProxyDomains.map((domain) => (
              <li key={domain} className="autopilot-learned-row">
                <span className="autopilot-learned-domain">{domain}</span>
                <button
                  type="button"
                  className="autopilot-learned-remove"
                  aria-label={text.remove}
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
