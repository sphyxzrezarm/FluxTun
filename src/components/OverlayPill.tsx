import { useEffect, useState } from 'react';
import { emit, listen } from '@tauri-apps/api/event';
import { AnimatePresence, motion } from "framer-motion";

import { api, invoke, onEvent } from "../lib/api";
import { formatRate } from "../lib/format";
import { t } from "../lib/i18n";
import { readStoredTheme } from "../lib/theme";
import type { Language, Theme } from "../types";
import { CountryFlag } from "./CountryFlag";

type VpnTelemetry = {
  connected: boolean;
  downloadSpeed: number;
  uploadSpeed: number;
  externalIp: string;
  countryCode: string;
  language: string;
};

const pillEase = [0.22, 1, 0.36, 1] as const;
const pillTransition = { duration: 0.25, ease: pillEase };

export function OverlayPill() {
  const [data, setData] = useState<VpnTelemetry>({
    connected: false,
    downloadSpeed: 0,
    uploadSpeed: 0,
    externalIp: "",
    countryCode: "",
    language: "ru",
  });
  const [isHovered, setIsHovered] = useState(false);
  const [busy, setBusy] = useState(false);
  const [theme, setTheme] = useState<Theme>(() => {
  const storedTheme = readStoredTheme();
  const initialTheme = storedTheme ? storedTheme : 'dark';
  emit('theme-changed', initialTheme);
  return initialTheme;
});
  const lang: Language = data.language === "en" ? "en" : "ru";
  const mono = theme === "monochrome";

  useEffect(() => {
  const sync = () => {
    const newTheme = readStoredTheme() || 'dark';
    setTheme(newTheme);
    emit('theme-changed', newTheme);
  };
  window.addEventListener('storage', sync);
  const timer = window.setInterval(sync, 2000);
  return () => {
    window.removeEventListener('storage', sync);
    window.clearInterval(timer);
  };
}, []);

useEffect(() => {
  let unlisten: (() => void) | undefined;
  listen<Theme>('theme-changed', (event) => {
    setTheme(event.payload);
  }).then((fn) => {
    unlisten = fn;
  });
  return () => {
    if (unlisten) unlisten();
  };
}, []);

  useEffect(() => {
    let stop = () => {};
    void onEvent<VpnTelemetry>("vpn-telemetry", (payload) => {
      if (!payload) return;
      setData(payload);
    }).then((unlisten) => {
      stop = unlisten;
    });
    return () => stop();
  }, []);

  async function toggleVpn() {
    if (busy) return;
    setBusy(true);
    try {
      if (data.connected) await api.disconnect();
      else await api.connect();
    } catch {
      /* the next telemetry tick keeps the real status */
    } finally {
      setBusy(false);
    }
  }

  async function hide() {
    try {
      await invoke("set_overlay_visible", { visible: false });
    } catch {
      /* the visibility event keeps the toggle on the real state */
    }
  }

  const ip = data.externalIp.trim() || t(lang, "overlayLocalIp");

  return (
    <div className="pointer-events-none flex h-full w-full items-start justify-end bg-transparent px-2 pt-2">
      <motion.div
        className={`pointer-events-auto w-max max-w-full border select-none shadow-[0_8px_32px_rgba(0,0,0,0.6)] backdrop-blur-xl px-3 py-2 text-xs text-white ${
          mono ? "border-white/15 bg-[#050505]/95" : "border-white/15 bg-[#0F1219]/85"
        }`}
        initial={{ opacity: 0, y: -8, scale: 0.97, borderRadius: 20 }}
        animate={{
          opacity: 1,
          y: 0,
          scale: 1,
          borderRadius: isHovered ? 16 : 20,
        }}
        transition={pillTransition}
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
      >
        <div className="flex h-10 items-center gap-2 whitespace-nowrap">
          <span className="flex shrink-0 items-center gap-1.5">
            <i
              className={`h-2 w-2 shrink-0 rounded-full ${
                data.connected
                  ? mono
                    ? "bg-white shadow-[0_0_8px_rgba(255,255,255,0.75)]"
                    : "bg-emerald-400 shadow-[0_0_8px_#34d399]"
                  : "bg-slate-400"
              }`}
            />
            <span className="shrink-0">{data.connected ? t(lang, "overlayOn") : t(lang, "overlayOff")}</span>
          </span>
          <span className="shrink-0 tabular-nums text-white/90">↓ {formatRate(data.downloadSpeed)}</span>
          <span className="shrink-0 tabular-nums text-white/90">↑ {formatRate(data.uploadSpeed)}</span>
          <span className="flex shrink-0 items-center gap-1.5">
            <CountryFlag code={data.countryCode} compact />
            <span className="shrink-0 tabular-nums">{ip}</span>
          </span>
        </div>
        <AnimatePresence initial={false}>
          {isHovered ? (
            <motion.div
              key="overlay-actions"
              className="overflow-hidden"
              initial={{ height: 0, opacity: 0 }}
              animate={{ height: "auto", opacity: 1 }}
              exit={{ height: 0, opacity: 0 }}
              transition={pillTransition}
            >
              <div className="mt-2 grid w-full grid-cols-2 gap-1.5 border-t border-white/10 pt-2">
                <button
                  type="button"
                  className={`h-7 rounded-xl border px-2 text-[11px] font-semibold ${
                    mono
                      ? 'border-white/40 bg-white/15 text-white hover:bg-white/25'
                      : (theme === 'light' ? 'border-rose-500/30 bg-rose-500/15 text-rose-700 hover:bg-rose-500/25' : 'border-white/15 bg-white/10 text-white hover:bg-white/20')
                  }`}
                  disabled={busy}
                  onClick={() => void toggleVpn()}
                >
                  {data.connected ? t(lang, "overlayDisconnect") : t(lang, "overlayConnect")}
                </button>
                <button
                  type="button"
                  className={`h-7 rounded-xl border px-2 text-[11px] ${
                    mono
                      ? 'border-white/40 bg-white/15 text-white hover:bg-white/25'
                      : (theme === 'light' ? 'border-slate-900/15 bg-slate-900/[0.06] text-slate-800 hover:bg-slate-900/[0.12]' : 'border-white/15 bg-white/10 text-white hover:bg-white/20')
                  }`}
                  onClick={() => void hide()}
                >
                  {t(lang, "overlayHide")}
                </button>
              </div>
            </motion.div>
          ) : null}
        </AnimatePresence>
      </motion.div>
    </div>
  );
}