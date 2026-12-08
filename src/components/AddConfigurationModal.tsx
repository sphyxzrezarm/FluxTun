import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { AnimatePresence, motion } from "framer-motion";

import { t, type Key } from "../lib/i18n";
import { decodeQrFile } from "../lib/qr";
import { useApp } from "../store/useApp";
import type { ImportConfigurationPayload } from "../types";

type ConfigKind = "subscription" | "key" | "json" | "qr";

const tabs: Array<{ id: ConfigKind; label: Key }> = [
  { id: "subscription", label: "typeSubscription" },
  { id: "key", label: "typeKey" },
  { id: "json", label: "typeJson" },
  { id: "qr", label: "typeQr" },
];

function detectQrKind(text: string): ImportConfigurationPayload["kind"] {
  const trimmed = text.trim();
  if (trimmed.startsWith("{") || trimmed.startsWith("[")) return "json";
  const lower = trimmed.toLowerCase();
  const singleLine = !lower.includes("\n");
  const shareLink = ["vless://", "vmess://", "trojan://", "ss://", "hy2://", "hysteria2://"]
    .some((scheme) => lower.includes(scheme));
  if (singleLine && !shareLink && (lower.startsWith("http://") || lower.startsWith("https://"))) {
    return "subscription";
  }
  return "key";
}

export function AddConfigurationModal() {
  const open = useApp((store) => store.importOpen);
  const setImport = useApp((store) => store.setImport);
  const importConfiguration = useApp((store) => store.importConfiguration);
  const lang = useApp((store) => store.state.settings.language);
  const [kind, setKind] = useState<ConfigKind>("subscription");
  const [subscriptionName, setSubscriptionName] = useState("");
  const [subscriptionUrl, setSubscriptionUrl] = useState("");
  const [keyName, setKeyName] = useState("");
  const [keyText, setKeyText] = useState("");
  const [jsonName, setJsonName] = useState("");
  const [jsonText, setJsonText] = useState("");
  const [allowInsecure, setAllowInsecure] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setKind("subscription");
    setSubscriptionName("");
    setSubscriptionUrl("");
    setKeyName("");
    setKeyText("");
    setJsonName("");
    setJsonText("");
    setAllowInsecure(false);
    setBusy(false);
    setError("");
  }, [open]);

  const takeQrText = useCallback(async (decoded: string | null) => {
    const text = decoded?.trim();
    if (!text) {
      setError(t(lang, "qrMiss"));
      return;
    }
    setBusy(true);
    setError("");
    try {
      await importConfiguration({ kind: detectQrKind(text), text, allowInsecure });
    } finally {
      setBusy(false);
    }
  }, [allowInsecure, importConfiguration, lang]);

  const takeQrFile = useCallback(async (file: Blob) => {
    try {
      await takeQrText(await decodeQrFile(file));
    } catch {
      setError(t(lang, "qrMiss"));
    }
  }, [lang, takeQrText]);

  useEffect(() => {
    if (!open || kind !== "qr") return;
    const onPaste = (event: ClipboardEvent) => {
      const item = Array.from(event.clipboardData?.items ?? []).find((entry) => entry.type.startsWith("image/"));
      const file = item?.getAsFile();
      if (!file) return;
      event.preventDefault();
      void takeQrFile(file);
    };
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [kind, open, takeQrFile]);

  async function submit() {
    if (busy) return;
    setError("");
    if (kind === "qr") {
      fileRef.current?.click();
      return;
    }
    let text = "";
    let name = "";
    if (kind === "subscription") {
      text = subscriptionUrl.trim();
      name = subscriptionName.trim();
      if (!/^https?:\/\//i.test(text)) {
        setError(t(lang, "invalidConfig"));
        return;
      }
    } else if (kind === "key") {
      text = keyText.trim();
      name = keyName.trim();
      if (!name) {
        const firstLine = text.split(/\r?\n/).map((line) => line.trim()).find(Boolean) ?? "";
        const hash = firstLine.indexOf("#");
        if (hash >= 0) {
          try {
            name = decodeURIComponent(firstLine.slice(hash + 1)).trim();
          } catch {
            name = firstLine.slice(hash + 1).trim();
          }
        }
      }
      if (!text) {
        setError(t(lang, "invalidConfig"));
        return;
      }
    } else {
      name = jsonName.trim();
      try {
        const parsed: unknown = JSON.parse(jsonText);
        if (typeof parsed !== "object" || parsed === null) {
          setError(t(lang, "invalidJson"));
          return;
        }
        text = JSON.stringify(parsed);
      } catch {
        setError(t(lang, "invalidJson"));
        return;
      }
    }
    setBusy(true);
    try {
      await importConfiguration({ kind, text, name, allowInsecure });
    } finally {
      setBusy(false);
    }
  }

  async function loadJsonFile(file: File | undefined) {
    if (!file) return;
    setError("");
    try {
      const text = await file.text();
      JSON.parse(text);
      setJsonText(text);
    } catch {
      setError(t(lang, "invalidJson"));
    }
  }

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          className="dialog-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          onClick={() => setImport(false)}
        >
          <motion.div
            role="dialog"
            aria-labelledby="add-config-title"
            className="dialog transition-all duration-200 ease-out"
            style={{ width: "min(520px, calc(100% - 36px))", maxHeight: "85vh", overflowY: "auto" }}
            initial={{ opacity: 0, y: 16, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 12, scale: 0.98 }}
            transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
            onClick={(event) => event.stopPropagation()}
          >
            <h2 id="add-config-title" className="text-[17px] font-semibold leading-[1.3] tracking-[-0.015em]">
              {t(lang, "addConfiguration")}
            </h2>
            <div className="seg mt-4 flex-wrap">
              {tabs.map((tab) => (
                <button
                  key={tab.id}
                  type="button"
                  className={kind === tab.id ? "active" : ""}
                  onClick={() => {
                    setKind(tab.id);
                    setError("");
                  }}
                >
                  {t(lang, tab.label)}
                </button>
              ))}
            </div>

            <div className="mt-4 flex flex-col gap-3">
              <div key={kind} className="config-kind-anim flex flex-col gap-3">
                {kind === "subscription" ? (
                  <>
                    <Field label={t(lang, "subscriptionName")}>
                      <input
                        className="search w-full"
                        value={subscriptionName}
                        placeholder={t(lang, "configName")}
                        onChange={(event) => setSubscriptionName(event.target.value)}
                      />
                    </Field>
                    <Field label={t(lang, "subscriptionUrl")}>
                      <input
                        className="search w-full"
                        value={subscriptionUrl}
                        placeholder="https://"
                        onChange={(event) => setSubscriptionUrl(event.target.value)}
                      />
                    </Field>
                  </>
                ) : null}
                {kind === "key" ? (
                  <>
                    <Field label={t(lang, "configName")}>
                      <input
                        className="search w-full"
                        value={keyName}
                        placeholder={t(lang, "configName")}
                        onChange={(event) => setKeyName(event.target.value)}
                      />
                    </Field>
                    <Field label={t(lang, "keyLink")}>
                      <textarea
                        className="search w-full resize-none"
                        rows={5}
                        style={{ minHeight: 112 }}
                        value={keyText}
                        placeholder="vless://"
                        onChange={(event) => setKeyText(event.target.value)}
                      />
                    </Field>
                  </>
                ) : null}
                {kind === "json" ? (
                  <>
                    <Field label={t(lang, "jsonName")}>
                      <input
                        className="search w-full"
                        value={jsonName}
                        placeholder={t(lang, "jsonName")}
                        onChange={(event) => setJsonName(event.target.value)}
                      />
                    </Field>
                    <Field label={t(lang, "jsonBody")}>
                      <textarea
                        className="search w-full resize-none"
                        rows={5}
                        style={{ minHeight: 112 }}
                        value={jsonText}
                        placeholder="{}"
                        onChange={(event) => setJsonText(event.target.value)}
                      />
                    </Field>
                    <button
                      type="button"
                      className="secondary"
                      onClick={() => fileRef.current?.click()}
                    >
                      {t(lang, "loadJsonFile")}
                    </button>
                  </>
                ) : null}
                {kind === "qr" ? (
                  <div className="rounded-[14px] border p-3" style={{ borderColor: "var(--border)", background: "var(--surface-2)" }}>
                    <button type="button" className="secondary w-full" onClick={() => fileRef.current?.click()}>
                      {t(lang, "qrImage")}
                    </button>
                    <p className="mt-2 text-xs" style={{ color: "var(--muted)" }}>
                      {t(lang, "qrPaste")}
                    </p>
                  </div>
                ) : null}
              </div>

              <button
                type="button"
                className={`switch ${allowInsecure ? "on" : ""}`}
                onClick={() => setAllowInsecure((value) => !value)}
              >
                <span className="text-sm">{t(lang, "allowInsecure")}</span>
                <span className={`knob glass-toggle-track${allowInsecure ? " is-on" : ""}`} aria-hidden>
                  <i className="glass-toggle-knob" />
                </span>
              </button>

              {error ? (
                <p className="text-xs" style={{ color: "var(--danger)" }}>
                  {error}
                </p>
              ) : null}
            </div>

            <div className="mt-4 flex gap-2">
              <button type="button" className="secondary flex-1" onClick={() => setImport(false)}>
                {t(lang, "cancel")}
              </button>
              <button type="button" className="glass-prominent flex-1 h-10 text-[13.5px] font-semibold" disabled={busy} onClick={() => void submit()}>
                {busy ? <span className="spinner" /> : t(lang, "appAdd")}
              </button>
            </div>

            <input
              ref={fileRef}
              className="sr-only"
              type="file"
              accept={kind === "json" ? ".json,application/json" : "image/*"}
              onChange={(event) => {
                const file = event.target.files?.[0];
                event.target.value = "";
                if (!file) return;
                if (kind === "json") void loadJsonFile(file);
                else void takeQrFile(file);
              }}
            />
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="block">
      <span className="mb-1.5 block text-xs" style={{ color: "var(--muted)" }}>
        {label}
      </span>
      {children}
    </label>
  );
}
