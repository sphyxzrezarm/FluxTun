import { useEffect, useState } from "react";
import { listenEvent } from "./api";
import { isTauri } from "./tauri";

type Listener = (suspended: boolean) => void;

let documentHidden = typeof document !== "undefined" && document.hidden;
let windowHidden = false;
let holdHiddenUntil = 0;
let visibilityEpoch = 0;
let suspended = documentHidden;
const listeners = new Set<Listener>();
let resume: (() => void) | null = null;

function publish() {
  const next = documentHidden || windowHidden;
  if (next === suspended) return;
  suspended = next;
  document.documentElement.classList.toggle("app-suspended", next);
  listeners.forEach((listener) => listener(next));
  if (!next) resume?.();
}

export function isSuspended() {
  return suspended;
}

export function subscribePresence(listener: Listener) {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function markWindowHidden(hidden: boolean) {
  visibilityEpoch += 1;
  windowHidden = hidden;
  if (hidden) holdHiddenUntil = Date.now() + 500;
  publish();
}

export function onWindowResume(handler: () => void) {
  resume = handler;
}

export function useSuspended() {
  const [value, setValue] = useState(isSuspended);
  useEffect(() => subscribePresence(setValue), []);
  return value;
}

async function readWindowHidden() {
  if (!isTauri()) return document.hidden;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  const current = getCurrentWindow();
  const [visible, minimized] = await Promise.all([current.isVisible(), current.isMinimized()]);
  return !visible || minimized;
}

export function startPresence() {
  let alive = true;
  const onVisibility = () => {
    documentHidden = document.hidden;
    publish();
  };
  const onFocus = () => {
    if (Date.now() < holdHiddenUntil) return;
    const epoch = visibilityEpoch;
    void readWindowHidden().then((hidden) => {
      if (!alive || epoch !== visibilityEpoch) return;
      windowHidden = hidden;
      documentHidden = document.hidden;
      publish();
    });
  };
  document.addEventListener("visibilitychange", onVisibility);
  window.addEventListener("focus", onFocus);
  const stopEvent = listenEvent<boolean>("window-visibility", (visible) => {
    visibilityEpoch += 1;
    windowHidden = !visible;
    if (!visible) holdHiddenUntil = Date.now() + 500;
    publish();
  });
  const epoch = visibilityEpoch;
  void readWindowHidden().then((hidden) => {
    if (!alive || epoch !== visibilityEpoch) return;
    windowHidden = hidden;
    publish();
  });
  return () => {
    alive = false;
    document.removeEventListener("visibilitychange", onVisibility);
    window.removeEventListener("focus", onFocus);
    stopEvent();
  };
}
