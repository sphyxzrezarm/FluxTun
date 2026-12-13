import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AddConfigurationModal } from "./components/AddConfigurationModal";
import { AdminDialog } from "./components/AdminDialog";
import { ConflictWarningModal } from "./components/ConflictWarningModal";
import { SupportModal } from "./components/SupportModal";
import { HomeView } from "./components/HomeView";
import { LogsView } from "./components/LogsView";
import { RoutingView } from "./components/RoutingView";
import { ServersView } from "./components/ServersView";
import { SettingsView } from "./components/SettingsView";
import { Sidebar } from "./components/Sidebar";
import { SnowfallOverlay } from "./components/SnowfallOverlay";
import { TitleBar } from "./components/TitleBar";
import { AutopilotToast } from "./components/AutopilotToast";
import { Toasts } from "./components/Toasts";
import { isTauri } from "./lib/tauri";
import { invoke } from "./lib/api";
import { readSnowfall, subscribeSnowfall } from "./lib/snowfall";
import { useApp } from "./store/useApp";
import type { ConflictingApp } from "./types";

export function App() {
  const ready = useApp((store) => store.ready);
  const tab = useApp((store) => store.tab);
  const theme = useApp((store) => store.state.settings.theme);
  const accent = useApp((store) => store.state.settings.accent);
  const language = useApp((store) => store.state.settings.language);
  const [snowfall, setSnowfall] = useState<boolean>(readSnowfall);
  const launchSync = useRef(false);

  useEffect(() => {
    const handlePointerMove = (event: PointerEvent) => {
      const target = event.target instanceof Element ? event.target.closest<HTMLElement>(".glass-pill") : null;
      if (!target) return;
      const rect = target.getBoundingClientRect();
      target.style.setProperty("--mx", `${event.clientX - rect.left}px`);
      target.style.setProperty("--my", `${event.clientY - rect.top}px`);
    };
    window.addEventListener("pointermove", handlePointerMove);
    return () => window.removeEventListener("pointermove", handlePointerMove);
  }, []);
  const [conflicts, setConflicts] = useState<ConflictingApp[] | null>(null);

  useEffect(() => {
    document.body.classList.toggle("browser-preview", !isTauri());
    let alive = true;
    let unsub = () => {};
    void useApp.getState().boot().then((done) => {
      if (alive) unsub = done;
      else done();
    });
    return () => {
      alive = false;
      unsub();
    };
  }, []);

  useEffect(() => {
    document.documentElement.lang = language;
  }, [language]);

  useEffect(() => {
    const sync = () => setSnowfall(readSnowfall());
    return subscribeSnowfall(sync);
  }, []);

  useEffect(() => {
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void invoke<ConflictingApp[]>("detect_conflicting_apps")
        .then((apps) => {
          if (!cancelled && apps.length > 0) setConflicts(apps);
        })
        .catch(() => {});
    }, 800);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, []);

  useEffect(() => {
    if (!ready || launchSync.current) return;
    launchSync.current = true;
    void useApp.getState().syncOnLaunch();
  }, [ready]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "v") return;
      const target = event.target as HTMLElement | null;
      const tag = target?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || target?.isContentEditable) return;
      if (useApp.getState().importOpen) return;
      event.preventDefault();
      void useApp.getState().importClipboard();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.repeat) return;
      const target = event.target instanceof HTMLElement ? event.target : null;
      const tag = target?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA") return;
      if (document.querySelector("[data-overlay-hotkey-recording]")) return;
      const spec = useApp.getState().state.settings.overlayHotkey || "Alt+V";
      if (!overlayHotkeyMatches(event, spec)) return;
      event.preventDefault();
      void invoke("toggle_overlay");
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="shell" data-theme={theme} data-accent={accent}>
      {snowfall ? <SnowfallOverlay theme={theme} /> : null}
      <TitleBar />
      {ready ? (
        <div className="workspace">
          <Sidebar />
          <div className="stage">
            <AnimatePresence mode="wait">
              <motion.div
                key={tab}
                className="page"
                initial={{ opacity: 0, y: 8 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -6 }}
                transition={{ duration: 0.18 }}
              >
                {tab === "home" ? <HomeView /> : null}
                {tab === "servers" ? <ServersView /> : null}
                {tab === "routing" ? <RoutingView /> : null}
                {tab === "logs" ? <LogsView /> : null}
                {tab === "settings" ? <SettingsView /> : null}
              </motion.div>
            </AnimatePresence>
          </div>
        </div>
      ) : (
        <div className="boot"><div className="spinner" /></div>
      )}
      <AdminDialog />
      <SupportModal />
      <AddConfigurationModal />
      <ConflictWarningModal apps={conflicts} onDismiss={() => setConflicts(null)} />
      <Toasts />
      <AutopilotToast />
    </div>
  );
}

function overlayHotkeyMatches(event: KeyboardEvent, spec: string): boolean {
  const parts = spec.split("+").map((part) => part.trim().toLowerCase()).filter(Boolean);
  if (parts.length < 2) return false;
  const keyName = parts[parts.length - 1];
  const mods = new Set(parts.slice(0, -1));
  const alt = mods.has("alt");
  const ctrl = mods.has("ctrl") || mods.has("control");
  const shift = mods.has("shift");
  const win = mods.has("win") || mods.has("meta") || mods.has("super");
  if (event.altKey !== alt || event.ctrlKey !== ctrl || event.shiftKey !== shift || event.metaKey !== win) return false;
  return pressedHotkey(event) === keyName;
}

function pressedHotkey(event: KeyboardEvent): string {
  if (event.code === "Space" || event.key === " ") return "space";
  if (event.key === "Tab" || event.code === "Tab") return "tab";
  if (event.key === "`" || event.key === "~" || event.code === "Backquote") return "~";
  if (/^F(?:[1-9]|1[0-2])$/i.test(event.key)) return event.key.toLowerCase();
  if (event.code.startsWith("Key") && event.code.length === 4) return event.code.slice(3).toLowerCase();
  if (event.code.startsWith("Digit") && event.code.length === 6) return event.code.slice(5);
  return event.key.toLowerCase();
}
