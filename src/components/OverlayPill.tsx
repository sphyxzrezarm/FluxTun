import { useEffect, useRef, useState } from 'react';
import { listen } from "@tauri-apps/api/event";
import { cursorPosition, getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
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
  const pillRef = useRef<HTMLDivElement | null>(null);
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

  useEffect(() => {
    const node = pillRef.current;
    if (!node) return;
    const window_ = getCurrentWindow();
    let frame = 0;
    let width = 0;
    let height = 0;

    const commit = (nextWidth: number, nextHeight: number) => {
      if (nextWidth === width && nextHeight === height) return;
      width = nextWidth;
      height = nextHeight;
      void window_.setSize(new LogicalSize(nextWidth, nextHeight)).catch(() => {});
    };

    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      const box = entry?.borderBoxSize?.[0];
      const nextWidth = Math.ceil(box ? box.inlineSize : node.offsetWidth);
      const nextHeight = Math.ceil(box ? box.blockSize : node.offsetHeight);
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => commit(nextWidth, nextHeight));
    });

    observer.observe(node);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, []);

  useEffect(() => {
    const window_ = getCurrentWindow();
    let disposed = false;
    let ignoring = false;
    let timer = 0;

    const apply = async (next: boolean) => {
      if (next === ignoring) return;
      ignoring = next;
      try {
        await window_.setIgnoreCursorEvents(next);
      } catch {
        ignoring = !next;
      }
    };

    const sync = (inside: boolean) => {
      if (disposed) return;
      void apply(!inside);
      setIsHovered(inside);
    };

    const onMove = (event: MouseEvent) => {
      if (pillRef.current?.contains(event.target as Node)) sync(true);
    };
    const onLeave = () => sync(false);

    window.addEventListener("mousemove", onMove);
    document.addEventListener("mouseleave", onLeave);

    const tick = async () => {
      try {
        const [cursor, position, scale] = await Promise.all([
          cursorPosition(),
          window_.innerPosition(),
          window_.scaleFactor(),
        ]);
        const node = pillRef.current;
        if (disposed || !node) return;
        const rect = node.getBoundingClientRect();
        const x = (cursor.x - position.x) / scale;
        const y = (cursor.y - position.y) / scale;
        sync(x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom);
      } catch {
      } finally {
        if (!disposed) timer = window.setTimeout(tick, 60);
      }
    };

    void tick();

    return () => {
      disposed = true;
      window.clearTimeout(timer);
      window.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseleave", onLeave);
      void window_.setIgnoreCursorEvents(false).catch(() => {});
    };
  }, []);

  async function toggleVpn() {
    if (busy) return;
    setBusy(true);
    try {
      if (data.connected) await api.disconnect();
      else await api.connect();
    } catch {
    } finally {
      setBusy(false);
    }
  }

  async function hide() {
    try {
      await invoke("set_overlay_visible", { visible: false });
    } catch {
    }
  }

  const ip = data.externalIp.trim() || t(lang, "overlayLocalIp");

  const capsuleClass = light
    ? "bg-white/92 backdrop-blur-2xl border border-slate-300/90 text-slate-900"
    : mono
      ? "bg-[#141417]/78 backdrop-blur-2xl border border-white/[0.16] text-white"
      : "bg-[#161822]/80 backdrop-blur-2xl border border-white/[0.15] text-white";
  const topMuted = light ? "text-slate-700" : "text-white/80";
  const ipClass = light ? "text-slate-900 font-semibold" : "text-white font-semibold";
  const dividerClass = light ? "border-slate-300/80" : "border-white/[0.12]";
  const toggleClass = data.connected
    ? light
      ? "bg-rose-100 hover:bg-rose-200 text-rose-800 border border-rose-300 font-semibold"
      : mono
        ? "bg-white text-black font-semibold hover:bg-neutral-200 border-transparent"
        : "bg-white/[0.12] hover:bg-white/[0.2] text-white border border-white/[0.16] font-semibold"
    : light
      ? "bg-indigo-600 hover:bg-indigo-700 text-white border border-indigo-600 font-semibold"
      : mono
        ? "bg-white text-black font-semibold hover:bg-neutral-200 border-transparent"
        : "bg-white/[0.12] hover:bg-white/[0.2] text-white border border-white/[0.16] font-semibold";
  const hideClass = light
    ? "bg-slate-200/90 hover:bg-slate-300 text-slate-900 border border-slate-300 font-medium"
    : mono
      ? "bg-white/[0.10] hover:bg-white/[0.18] text-white border border-white/[0.18] font-medium"
      : "bg-white/[0.08] hover:bg-white/[0.14] text-white border border-white/[0.14] font-medium";

  return (
    <div className="pointer-events-none flex h-full w-full items-start justify-end bg-transparent">
      <motion.div
        ref={pillRef}
        className={`pointer-events-auto w-max max-w-[720px] border select-none px-3 py-2 text-xs ${capsuleClass}`}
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