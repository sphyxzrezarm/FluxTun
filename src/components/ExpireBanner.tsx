import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { isSuspended, subscribePresence } from "../lib/presence";
import { useApp } from "../store/useApp";
import type { Language, Subscription } from "../types";

const SOON_MS = 3 * 86_400_000;

export function ExpireBanner() {
  const subscriptions = useApp((store) => store.state.subscriptions);
  const lang = useApp((store) => store.state.settings.language);
  const [now, setNow] = useState(() => Date.now());
  const [hidden, setHidden] = useState(false);

  useEffect(() => {
    let timer = 0;
    const stop = () => {
      if (!timer) return;
      window.clearInterval(timer);
      timer = 0;
    };
    const start = () => {
      if (timer || isSuspended()) return;
      setNow(Date.now());
      timer = window.setInterval(() => setNow(Date.now()), 30_000);
    };
    start();
    const unsub = subscribePresence((hidden) => {
      if (hidden) stop();
      else start();
    });
    return () => {
      stop();
      unsub();
    };
  }, []);

  const alerts = subscriptions
    .map((sub) => expiryState(sub, now))
    .filter((item): item is ExpiryState => item != null);
  if (hidden || alerts.length === 0) return null;

  return (
    <div className="expire-stack">
      {alerts.map((alert) => (
        <article key={alert.sub.id} className="expire-banner glass">
          <div className="min-w-0">
            <div className="truncate text-[13px] font-semibold leading-[1.35] tracking-[-0.01em]">{alert.sub.name}</div>
            <div className="mt-0.5 text-[12px] leading-[1.4] tabular-nums" style={{ color: "var(--muted)" }}>
              {alert.expired ? t(lang, "subscriptionExpired") : `${t(lang, "subscriptionExpiresSoon")} · ${formatRemain(alert.remainMs, lang)}`}
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {alert.renewUrl ? (
              <button type="button" className="glass-pill h-8 shrink-0 px-3 text-[12.5px] font-semibold" onClick={() => void api.openExternal(alert.renewUrl)}>
                {t(lang, "renew")}
              </button>
            ) : null}
            <button
              type="button"
              className="expire-close"
              aria-label={t(lang, "dismissNotice")}
              onClick={() => setHidden(true)}
            >
              <X size={14} strokeWidth={2} />
            </button>
          </div>
        </article>
      ))}
    </div>
  );
}

type ExpiryState = {
  sub: Subscription;
  expired: boolean;
  remainMs: number;
  renewUrl: string;
};

export function subscriptionRenewUrl(sub: Subscription): string {
  const candidates = [sub.renewUrl ?? "", sub.webPageUrl, sub.supportUrl];
  return candidates.find((url) => url.startsWith("https://") || url.startsWith("http://")) ?? "";
}

export function expiryState(sub: Subscription, now = Date.now()): ExpiryState | null {
  if (!(sub.expire > 0)) return null;
  const remainMs = sub.expire * 1000 - now;
  if (remainMs >= SOON_MS) return null;
  return {
    sub,
    expired: remainMs <= 0,
    remainMs: Math.max(0, remainMs),
    renewUrl: subscriptionRenewUrl(sub),
  };
}

export function formatRemain(ms: number, lang: Language): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const days = Math.floor(total / 86_400);
  const hours = Math.floor((total % 86_400) / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  if (lang === "en") {
    if (days > 0) return `${days}d ${hours}h`;
    if (hours > 0) return `${hours}h ${minutes}m`;
    return `${minutes}m`;
  }
  if (days > 0) return `${days} д ${hours} ч`;
  if (hours > 0) return `${hours} ч ${minutes} мин`;
  return `${minutes} мин`;
}
