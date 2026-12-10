import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { OverlayPill } from "./components/OverlayPill";
import "./index.css";
import "./autopilot.css";

const params = new URLSearchParams(window.location.search);
const overlay = params.get("window") === "overlay" || window.location.hash.includes("/overlay");

if (overlay) {
  document.documentElement.classList.add("overlay-mode", "overlay-window");
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>{overlay ? <OverlayPill /> : <App />}</StrictMode>,
);
