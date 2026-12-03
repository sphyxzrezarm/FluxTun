import { useEffect, useState } from 'react';
import { listen } from "@tauri-apps/api/event";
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
  const [theme, setTheme] = useState<Theme>(() => readStoredTheme() ?? "dark");
  const lang: Language = data.language === "en" ? "en" : "ru";
  const mono = theme === "monochrome";
  const light = theme === "light";

  useEffect(() => {
    let active = true;
    const apply = (value: unknown) => {
      if (!active) return;
      if (value === "dark" || value === "light" || value === "monochrome") setTheme(value);
    };

    apply(readStoredTheme());
    void api
      .getState()
      .then((state) => apply(state.settings.theme))
      .catch(() => {});

    const onStorage = (event: StorageEvent) => {
      if (event.key && event.key !== "fluxtun.theme") return;
      apply(readStoredTheme());
    };
    window.addEventListener("storage", onStorage);

    let unlistenTheme = () => {};
    void listen<Theme>("theme-changed", (event) => {
      apply(event.payload);
    }).then((fn) => {
      unlistenTheme = fn;
    });

    return () => {
      active = false;
      window.removeEventListener("storage", onStorage);
      unlistenTheme();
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

  const capsuleClass = light
    ? "bg-[#F8FAFC] text-slate-900 border-slate-300 shadow-[0_8px_24px_rgba(15,23,42,0.22)]"
    : mono
      ? "border-white/15 bg-[#050505]/95 text-white shadow-[0_8px_32px_rgba(0,0,0,0.6)] backdrop-blur-xl"
      : "border-white/15 bg-[#0F1219]/85 text-white shadow-[0_8px_32px_rgba(0,0,0,0.6)] backdrop-blur-xl";
  const topMuted = light ? "text-slate-700" : "text-white/90";
  const ipClass = light ? "text-slate-900 font-semibold" : "text-white";
  const dividerClass = light ? "border-slate-200" : "border-white/10";
  const toggleClass = data.connected
    ? light
      ? "bg-rose-100 hover:bg-rose-200 text-rose-800 border-rose-300 font-semibold"
      : mono
        ? "bg-white text-black font-semibold hover:bg-neutral-200 border-white/40"
        : "border-white/15 bg-white/10 text-white hover:bg-white/20 font-semibold"
    : light
      ? "bg-indigo-600 hover:bg-indigo-700 text-white font-semibold shadow-xs border-indigo-600"
      : mono
        ? "bg-white text-black font-semibold hover:bg-neutral-200 border-white/40"
        : "border-white/15 bg-white/10 text-white hover:bg-white/20 font-semibold";
  const hideClass = light
    ? "bg-slate-200/90 hover:bg-slate-300 text-slate-900 border-slate-300 font-medium"
    : mono
      ? "bg-white/15 hover:bg-white/25 text-white border-white/30 font-medium"
      : "border-white/15 bg-white/10 text-white hover:bg-white/20 font-medium";

  return (
    <div className="pointer-events-none flex h-full w-full items-start justify-end bg-transparent px-2 pt-2">
      <motion.div
        className={`pointer-events-auto w-max max-w-full border select-none px-3 py-2 text-xs ${capsuleClass}`}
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
                  : light
                    ? "bg-slate-400"
                    : "bg-slate-400"
              }`}
            />
            <span className="shrink-0">{data.connected ? t(lang, "overlayOn") : t(lang, "overlayOff")}</span>
          </span>
          <span className={`shrink-0 tabular-nums ${topMuted}`}>↓ {formatRate(data.downloadSpeed)}</span>
          <span className={`shrink-0 tabular-nums ${topMuted}`}>↑ {formatRate(data.uploadSpeed)}</span>
          <span className="flex shrink-0 items-center gap-1.5">
            <CountryFlag code={data.countryCode} compact />
            <span className={`shrink-0 tabular-nums ${ipClass}`}>{ip}</span>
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
              <div className={`mt-2 grid w-full grid-cols-2 gap-1.5 border-t pt-2 ${dividerClass}`}>
                <button
                  type="button"
                  className={`h-7 rounded-xl border px-2 text-[11px] ${toggleClass}`}
                  disabled={busy}
                  onClick={() => void toggleVpn()}
                >
                  {data.connected ? t(lang, "overlayDisconnect") : t(lang, "overlayConnect")}
                </button>
                <button
                  type="button"
                  className={`h-7 rounded-xl border px-2 text-[11px] ${hideClass}`}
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