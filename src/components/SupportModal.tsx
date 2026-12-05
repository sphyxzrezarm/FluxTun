import { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check, Coffee, Copy } from "lucide-react";

import { SUPPORT_CONFIG, openSupportLink } from "../lib/support";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

type CopiedField = "ton" | "usdt" | null;

export function SupportModal() {
  const open = useApp((store) => store.supportOpen);
  const setSupport = useApp((store) => store.setSupport);
  const pushToast = useApp((store) => store.pushToast);
  const lang = useApp((store) => store.state.settings.language);
  const [copied, setCopied] = useState<CopiedField>(null);

  const showBoosty = SUPPORT_CONFIG.boostyUrl.trim() !== "";
  const showSbp = SUPPORT_CONFIG.sbpUrl.trim() !== "";
  const showTon = SUPPORT_CONFIG.tonAddress.trim() !== "";
  const showUsdt = SUPPORT_CONFIG.usdtTrc20Address.trim() !== "";
  const hasWays = showBoosty || showSbp || showTon || showUsdt;

  async function copy(field: CopiedField, value: string) {
    if (!field) return;
    await navigator.clipboard.writeText(value);
    setCopied(field);
    pushToast(t(lang, "supportCopied"));
    window.setTimeout(() => setCopied((current) => (current === field ? null : current)), 2000);
  }

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          className="dialog-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => setSupport(false)}
        >
          <motion.div
            role="dialog"
            aria-labelledby="support-title"
            className="dialog mx-4 w-full max-w-md p-5"
            initial={{ opacity: 0, y: 16, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 12, scale: 0.98 }}
            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
            onClick={(event) => event.stopPropagation()}
          >
            <div className="mb-3 flex items-center gap-2 text-[var(--text)]">
              <Coffee className="h-5 w-5 text-[var(--accent)]" strokeWidth={1.8} />
              <h2 id="support-title" className="text-[17px] font-semibold leading-[1.3] tracking-[-0.015em]" style={{ fontFamily: '"SF Pro Display", "SF Pro", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif' }}>
                {t(lang, "supportTitle")}
              </h2>
            </div>
            <p className="text-[12.5px] leading-[1.45] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>
              {t(lang, "supportBody")}
            </p>
            {hasWays ? (
              <div className="mt-4 flex flex-col gap-2">
                {showBoosty ? (
                  <button type="button" className="primary" onClick={() => void openSupportLink(SUPPORT_CONFIG.boostyUrl)}>
                    {t(lang, "supportBoosty")}
                  </button>
                ) : null}
                {showSbp ? (
                  <button type="button" className="secondary" onClick={() => void openSupportLink(SUPPORT_CONFIG.sbpUrl)}>
                    {t(lang, "supportSbp")}
                  </button>
                ) : null}
                {showTon ? (
                  <CopyField
                    label={t(lang, "supportTon")}
                    value={SUPPORT_CONFIG.tonAddress}
                    copied={copied === "ton"}
                    onCopy={() => void copy("ton", SUPPORT_CONFIG.tonAddress)}
                  />
                ) : null}
                {showUsdt ? (
                  <CopyField
                    label={t(lang, "supportUsdt")}
                    value={SUPPORT_CONFIG.usdtTrc20Address}
                    copied={copied === "usdt"}
                    onCopy={() => void copy("usdt", SUPPORT_CONFIG.usdtTrc20Address)}
                  />
                ) : null}
              </div>
            ) : null}
            <button type="button" className="secondary mt-4 w-full" onClick={() => setSupport(false)}>
              {t(lang, "supportClose")}
            </button>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}

function CopyField({
  label,
  value,
  copied,
  onCopy,
}: {
  label: string;
  value: string;
  copied: boolean;
  onCopy: () => void;
}) {
  return (
    <div className="rounded-[14px] border p-2.5" style={{ borderColor: "var(--border)", background: "var(--surface-2)" }}>
      <span className="mb-1.5 block text-xs" style={{ color: "var(--muted)" }}>
        {label}
      </span>
      <div className="flex items-center gap-2">
        <input className="search min-w-0 flex-1 text-xs" readOnly value={value} onFocus={(event) => event.target.select()} />
        <button type="button" className="icon-btn" aria-label={label} onClick={onCopy}>
          {copied ? <Check className="h-4 w-4 text-emerald-400" strokeWidth={2} /> : <Copy className="h-4 w-4" strokeWidth={1.8} />}
        </button>
      </div>
    </div>
  );
}