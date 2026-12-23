import { useEffect, useRef, useState, type CSSProperties } from "react";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { AnimatePresence, motion } from "framer-motion";
import { Gamepad2, Lock, Unlock } from "lucide-react";

import { api, invoke, listenEvent } from "../lib/api";
import { isTauri } from "../lib/tauri";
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
  hotkeyLocked: boolean;
  autoSelect: boolean;
  autoCaption: string;
};

const pillEase = [0.22, 1, 0.36, 1] as const;
const pillTransition = { duration: 0.25, ease: pillEase };
const slotEase = "opacity 0.18s cubic-bezier(0.22, 1, 0.36, 1), transform 0.18s cubic-bezier(0.22, 1, 0.36, 1)";

const metricStyle: CSSProperties = {
  fontVariantNumeric: "tabular-nums",
  whiteSpace: "nowrap",
  minWidth: 72,
};

const gameSlot: CSSProperties = {
  fontVariantNumeric: "tabular-nums",
  whiteSpace: "nowrap",
  display: "inline-block",
};

const gameHudStyle: CSSProperties = {
  minWidth: 196,
  fontVariantNumeric: "tabular-nums",
  whiteSpace: "nowrap",
};

type GameHud = {
  name: string;
  pingMs: number | null;
};

function revealStyle(open: boolean): CSSProperties {
  return {
    opacity: open ? 1 : 0,
    transform: open ? "translateX(0)" : "translateX(6px)",
    visibility: open ? "visible" : "hidden",
    pointerEvents: open ? "auto" : "none",
    position: open ? "relative" : "absolute",
    inset: open ? undefined : 0,
    transition: slotEase,
  };
}

type ChannelQuality = {
  pingMs: number | null;
  jitterMs: number;
  packetLoss: number;
};

export function OverlayPill() {
  const [data, setData] = useState<VpnTelemetry>({
    connected: false,
    downloadSpeed: 0,
    uploadSpeed: 0,
    externalIp: "",
    countryCode: "",
    language: "ru",
    hotkeyLocked: false,
    autoSelect: false,
    autoCaption: "",
  });
  const [isHovered, setIsHovered] = useState(false);
  const [busy, setBusy] = useState(false);
  const [lockBusy, setLockBusy] = useState(false);
  const [gameHud, setGameHud] = useState(false);
  const [quality, setQuality] = useState<ChannelQuality | null>(null);
  const [game, setGame] = useState<GameHud | null>(null);
  const pillRef = useRef<HTMLDivElement | null>(null);
  const hoverTimer = useRef<number | null>(null);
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

    const stopTheme = listenEvent<Theme>("theme-changed", apply);

    return () => {
      active = false;
      window.removeEventListener("storage", onStorage);
      stopTheme();
    };
  }, []);

  useEffect(() => {
    return listenEvent<VpnTelemetry>("vpn-telemetry", (payload) => {
      if (!payload) return;
      setData(payload);
    });
  }, []);

  useEffect(() => {
    const node = pillRef.current;
    if (!node || !isTauri()) return;
    let window_;
    try {
      window_ = getCurrentWindow();
    } catch {
      return;
    }
    let frame = 0;
    let currentW = 0;
    let currentH = 0;
    let targetW = 0;
    let targetH = 0;
    let sentW = 0;
    let sentH = 0;
    let running = false;

    const paint = (width: number, height: number) => {
      const nextW = Math.ceil(width);
      const nextH = Math.ceil(height);
      if (nextW <= 50 || nextH <= 20) return;
      if (nextW === sentW && nextH === sentH) return;
      sentW = nextW;
      sentH = nextH;
      void window_.setSize(new LogicalSize(nextW, nextH)).catch(() => {});
    };

    const settle = () => {
      currentW = targetW;
      currentH = targetH;
      running = false;
      paint(currentW, currentH);
    };

    const step = () => {
      const dw = targetW - currentW;
      const dh = targetH - currentH;
      if (Math.abs(dw) < 0.5 && Math.abs(dh) < 0.5) {
        settle();
        return;
      }
      currentW += dw * 0.48;
      currentH += dh * 0.48;
      paint(currentW, currentH);
      frame = requestAnimationFrame(step);
    };

    const aim = (contentW: number, contentH: number) => {
      if (contentW <= 50 || contentH <= 20) return;
      const nextW = Math.ceil(contentW) + 10;
      const nextH = Math.ceil(contentH) + 10;
      if (nextW === targetW && nextH === targetH) return;
      targetW = nextW;
      targetH = nextH;
      if (!running) {
        running = true;
        frame = requestAnimationFrame(step);
      }
    };

    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      const box = entry?.borderBoxSize?.[0];
      const rect = box ? { width: box.inlineSize, height: box.blockSize } : node.getBoundingClientRect();
      aim(rect.width, rect.height);
    });

    observer.observe(node);
    const rect = node.getBoundingClientRect();
    aim(rect.width, rect.height);
    return () => {
      running = false;
      cancelAnimationFrame(frame);
      observer.disconnect();
    };
  }, []);

  useEffect(
    () => () => {
      if (hoverTimer.current !== null) window.clearTimeout(hoverTimer.current);
    },
    [],
  );

  useEffect(() => {
    if (!gameHud) {
      setQuality(null);
      setGame(null);
      return;
    }
    let stop = false;
    let timer = 0;
    const run = async () => {
      try {
        const [next, live] = await Promise.all([
          invoke<ChannelQuality>("get_channel_quality"),
          invoke<GameHud | null>("get_game_hud"),
        ]);
        if (!stop) {
          setQuality(next);
          setGame(live);
        }
      } catch {
        if (!stop) {
          setQuality(null);
          setGame(null);
        }
      }
      if (!stop) timer = window.setTimeout(() => void run(), 2500);
    };
    void run();
    return () => {
      stop = true;
      window.clearTimeout(timer);
    };
  }, [gameHud]);

  function openActions() {
    if (hoverTimer.current !== null) {
      window.clearTimeout(hoverTimer.current);
      hoverTimer.current = null;
    }
    setIsHovered(true);
  }

  function closeActions() {
    if (hoverTimer.current !== null) window.clearTimeout(hoverTimer.current);
    hoverTimer.current = window.setTimeout(() => {
      hoverTimer.current = null;
      setIsHovered(false);
    }, 200);
  }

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

  async function toggleHotkeyLock() {
    if (lockBusy) return;
    setLockBusy(true);
    try {
      await api.updateSettings({ hotkeyLocked: !data.hotkeyLocked });
      setData((prev) => ({ ...prev, hotkeyLocked: !prev.hotkeyLocked }));
    } catch {
    } finally {
      setLockBusy(false);
    }
  }

  const ip = data.connected ? data.externalIp.trim() || t(lang, "exitUnknown") : t(lang, "overlayLocalIp");
  const sample = quality;
  const noAnswer = !sample || sample.pingMs == null;
  const pingText = noAnswer ? "—" : `${sample.pingMs}ms`;
  const jitterText = noAnswer ? "—" : `${sample.jitterMs}ms`;
  const lossText = !sample || sample.pingMs == null ? "—" : `${sample.packetLoss}%`;
  const gamePingText = !game || game.pingMs == null ? "—" : `${game.pingMs}ms`;
  const jitterHot = Boolean(sample && sample.pingMs != null && sample.jitterMs > 25);
  const lossHot = Boolean(sample && sample.packetLoss > 0);
  const spike = mono
    ? "font-semibold underline decoration-white/70 underline-offset-[3px]"
    : light
      ? "font-semibold text-slate-950 underline decoration-slate-500/80 underline-offset-[3px]"
      : "font-semibold text-white underline decoration-white/70 underline-offset-[3px]";
  const gameBtn = gameHud
    ? light
      ? "border-slate-400 bg-slate-900 text-white"
      : mono
        ? "border-white/55 bg-white text-black"
        : "border-white/40 bg-white/[0.14] text-white"
    : light
      ? "border-slate-300 bg-white text-slate-700"
      : "border-white/15 bg-transparent text-white/80";
  const lockBtn = data.hotkeyLocked
    ? light
      ? "border-slate-400 bg-slate-900 text-white"
      : mono
        ? "border-white/55 bg-white text-black"
        : "border-white/40 bg-white/[0.14] text-white"
    : light
      ? "border-slate-300 bg-white text-slate-700"
      : "border-white/15 bg-transparent text-white/80";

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
    <div className="pointer-events-none m-0 flex h-full w-full items-start justify-end bg-transparent p-0">
      <motion.div
        ref={pillRef}
        className={`pointer-events-auto w-max max-w-[860px] border select-none px-3 py-2 text-xs ${capsuleClass}`}
        initial={{ opacity: 0, y: -8, scale: 0.97, borderRadius: 20 }}
        animate={{
          opacity: 1,
          y: 0,
          scale: 1,
          borderRadius: isHovered ? 16 : 20,
        }}
        transition={pillTransition}
        onMouseEnter={openActions}
        onMouseLeave={closeActions}
      >
        <div className="flex h-10 items-center whitespace-nowrap">
          <div className="relative grid">
            <div className="col-start-1 row-start-1 flex items-center" style={revealStyle(!gameHud)}>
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
              <span
                className="flex items-center gap-2"
                style={{ ...revealStyle(data.connected), marginLeft: data.connected ? 8 : 0, position: "relative" }}
              >
                <span className={`inline-block ${topMuted}`} style={metricStyle}>↓ {formatRate(data.downloadSpeed)}</span>
                <span className={`inline-block ${topMuted}`} style={metricStyle}>↑ {formatRate(data.uploadSpeed)}</span>
              </span>
              <span className="ml-2 flex shrink-0 items-center gap-1.5">
                <CountryFlag code={data.connected ? data.countryCode : ""} compact />
                <span className={`shrink-0 tabular-nums ${ipClass}`}>{ip}</span>
              </span>
              {data.connected && data.autoSelect && data.autoCaption ? (
                <span className={`ml-2 min-w-0 max-w-[220px] truncate tabular-nums ${topMuted}`} title={data.autoCaption}>
                  {data.autoCaption}
                </span>
              ) : null}
            </div>
            <div className="col-start-1 row-start-1 flex items-center gap-2" style={{ ...revealStyle(gameHud), ...gameHudStyle }}>
              {game ? (
                <>
                  <span className={`inline-block ${topMuted}`} style={{ ...gameSlot, minWidth: 72 }}>VPN {pingText}</span>
                  <span className={`inline-block ${jitterHot ? spike : topMuted}`} style={{ ...gameSlot, minWidth: 72 }}>Jitter {jitterText}</span>
                  <span className={`inline-block ${lossHot ? spike : topMuted}`} style={{ ...gameSlot, minWidth: 58 }}>Loss {lossText}</span>
                  <span className={`inline-block ${topMuted}`} style={gameSlot}>| {game.name} {gamePingText}</span>
                </>
              ) : (
                <>
                  <span className={`inline-block ${topMuted}`} style={{ ...gameSlot, minWidth: 62 }}>Ping {pingText}</span>
                  <span className={`inline-block ${jitterHot ? spike : topMuted}`} style={{ ...gameSlot, minWidth: 72 }}>Jitter {jitterText}</span>
                  <span className={`inline-block ${lossHot ? spike : topMuted}`} style={{ ...gameSlot, minWidth: 58 }}>Loss {lossText}</span>
                </>
              )}
            </div>
          </div>
          <button
            style={{ marginLeft: 8 }}
            type="button"
            className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full border ${gameBtn}`}
            aria-pressed={gameHud}
            aria-label={t(lang, "overlayGameHud")}
            onClick={() => setGameHud((value) => !value)}
          >
            <Gamepad2 size={13} strokeWidth={1.8} />
          </button>
          <button
            style={{ marginLeft: 6 }}
            type="button"
            className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full border ${lockBtn}`}
            aria-pressed={data.hotkeyLocked}
            aria-label={t(lang, "overlayHotkeyLock")}
            disabled={lockBusy}
            onClick={() => void toggleHotkeyLock()}
          >
            {data.hotkeyLocked ? <Lock size={12} strokeWidth={1.9} /> : <Unlock size={12} strokeWidth={1.9} />}
          </button>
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
