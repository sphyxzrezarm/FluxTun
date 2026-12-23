import { useState, type ReactNode } from "react";
import { api } from "../lib/api";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";
import type { Language, Subscription } from "../types";
import { ExternalLinkIcon, InfoIcon, MegaphoneIcon } from "./Icons";
import { subscriptionRenewUrl } from "./ExpireBanner";

const LINK = /https?:\/\/[^\s<>]+|tg:\/\/[^\s<>]+/g;

export function ProviderLinks({ sub, lang }: { sub: Subscription; lang: Language }) {
  if (!sub.supportUrl && !sub.webPageUrl) return null;
  return (
    <span className="provider-links">
      {sub.supportUrl ? <LinkButton url={sub.supportUrl} label={t(lang, "providerSupport")} /> : null}
      {sub.webPageUrl ? <LinkButton url={sub.webPageUrl} label={t(lang, "providerSite")} /> : null}
    </span>
  );
}

export function SubscriptionSummary({ sub, lang }: { sub: Subscription; lang: Language }) {
  const announce = sub.announce.trim();
  const used = sub.upload + sub.download;
  const expired = sub.expire > 0 && sub.expire * 1000 <= Date.now();
  const hasQuota = !expired && (sub.total > 0 || used > 0 || sub.expire > 0);
  const renewUrl = subscriptionRenewUrl(sub);
  if (!announce && !hasQuota && !renewUrl && !expired) return null;
  const ratio = sub.total > 0 ? Math.min(1, used / sub.total) : 0;
  const warn = ratio > 0.85;
  const expireSoon = sub.expire > 0 && sub.expire * 1000 - Date.now() < 3 * 86_400_000;
  return (
    <div className="sub-summary">
      {announce ? (
        <p className="sub-announce text-xs text-white/65 mt-1 mb-2 leading-relaxed">{linkify(announce, (url) => void api.openExternal(url))}</p>
      ) : null}
      {expired ? (
        <div className="provider-quota">
          <div className="provider-quota-line">
            <b>{t(lang, "subscriptionExpired")}</b>
            {renewUrl ? (
              <button type="button" className="provider-link" onClick={() => void api.openExternal(renewUrl)}>
                {t(lang, "renew")}
              </button>
            ) : (
              <button type="button" className="provider-link" disabled>
                {t(lang, "renew")}
              </button>
            )}
          </div>
        </div>
      ) : hasQuota || renewUrl ? (
        <div className="provider-quota">
          <div className="provider-quota-line">
            {hasQuota ? (
              sub.total > 0 ? (
                <b className={warn ? "warn" : ""}>{formatGb(used)} / {formatGb(sub.total)} {t(lang, "gb")}</b>
              ) : (
                <b>{formatGb(used)} {t(lang, "gb")} • {t(lang, "unlimited")}</b>
              )
            ) : (
              <b />
            )}
            {sub.expire > 0 ? <span className={expireSoon ? "expire warn" : "expire"}>{t(lang, "until")} {formatExpire(sub.expire)}</span> : null}
            {renewUrl ? (
              <button type="button" className="provider-link" onClick={() => void api.openExternal(renewUrl)}>
                {t(lang, "renew")}
              </button>
            ) : null}
          </div>
          {sub.total > 0 ? (
            <div className={warn ? "quota-bar warn" : "quota-bar"} aria-hidden="true">
              <i style={{ width: `${Math.round(ratio * 100)}%` }} />
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

export function ProviderCard({ sub, lang }: { sub: Subscription; lang: Language }) {
  const [open, setOpen] = useState(false);
  const announceLines = new Set(sub.announce.split("\n").map((line) => line.trim()).filter(Boolean));
  const text = sub.notices
    .map((line) => line.trim())
    .filter((line) => line && !announceLines.has(line) && !isClientStub(line))
    .join("\n");
  if (!text) return null;
  const long = text.split("\n").length > 3 || text.length > 180;
  return (
    <section className="provider-card bg-white/5 border border-white/10 rounded-xl p-3">
      <div className="provider-head">
        <span className="provider-badge">
          <InfoIcon width={14} height={14} />
          <MegaphoneIcon width={14} height={14} />
          {t(lang, "providerMessage")}
        </span>
      </div>
      <p className={open || !long ? "provider-copy" : "provider-copy clamped"}>{text}</p>
      {long ? (
        <button type="button" className="text-btn" onClick={() => setOpen((value) => !value)}>
          {open ? t(lang, "collapse") : t(lang, "expand")}
        </button>
      ) : null}
    </section>
  );
}

function isClientStub(line: string) {
  const value = line.toLowerCase();
  return value.includes("не поддерживается")
    || value.includes("not supported")
    || value.includes("данный клиент")
    || value.includes("this client")
    || value.includes("установите")
    || value.includes("install happ");
}

function LinkButton({ url, label }: { url: string; label: string }) {
  const mono = useApp((store) => store.state.settings.theme === "monochrome");
  return (
    <button type="button" className={`provider-link${mono ? " text-neutral-400 hover:text-white" : ""}`} title={url} onClick={() => void api.openExternal(url)}>
      <ExternalLinkIcon width={14} height={14} />
      {label}
    </button>
  );
}

function linkify(text: string, open: (url: string) => void) {
  const parts = text.split(LINK);
  const links = text.match(LINK) ?? [];
  const nodes: ReactNode[] = [];
  parts.forEach((part, index) => {
    nodes.push(part);
    const url = links[index];
    if (url) {
      nodes.push(
        <button key={`${url}-${index}`} type="button" className="provider-inline" onClick={() => open(url)}>
          {url}
        </button>,
      );
    }
  });
  return nodes;
}

function formatGb(bytes: number) {
  const rounded = Math.round((bytes / 1_000_000_000) * 10) / 10;
  return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(1);
}

function formatExpire(unix: number) {
  const date = new Date(unix * 1000);
  const day = String(date.getDate()).padStart(2, "0");
  const month = String(date.getMonth() + 1).padStart(2, "0");
  return `${day}.${month}.${date.getFullYear()}`;
}
