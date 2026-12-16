import { motion } from "framer-motion";
import { useSuspended } from "../lib/presence";
import { PowerIcon } from "./Icons";
import type { ConnectionStatus } from "../types";

export function ConnectButton({ status, onClick }: { status: ConnectionStatus; onClick: () => void }) {
  const on = status === "connected";
  const busy = status === "connecting";
  const suspended = useSuspended();
  const live = on && !suspended;
  return (
    <div className="connect-wrap">
      <div className={on ? "orb on" : "orb"} />
      {live ? (
        <motion.span
          className="pulse-ring"
          animate={{ scale: [0.9, 1.16], opacity: [0.7, 0] }}
          transition={{ duration: 1.8, repeat: Infinity, ease: "easeOut" }}
        />
      ) : null}
      <motion.button
        className={on ? "connect-btn on relative inline-flex items-center justify-center p-0 leading-none aspect-square" : "connect-btn relative inline-flex items-center justify-center p-0 leading-none aspect-square"}
        onClick={onClick}
        disabled={busy}
        whileTap={{ scale: 0.96 }}
        animate={live ? { scale: [1, 1.035, 1] } : { scale: 1 }}
        transition={live ? { duration: 2.4, repeat: Infinity, ease: "easeInOut" } : { duration: 0.2 }}
        aria-label={on ? "Disconnect" : "Connect"}
      >
        <PowerIcon className="block m-0 shrink-0" />
      </motion.button>
      {busy ? <OrbitArc /> : null}
    </div>
  );
}

function OrbitArc() {
  return (
    <svg className="orbit-arc" viewBox="0 0 100 100" aria-hidden="true">
      <defs>
        <linearGradient id="orbit-glass" gradientUnits="userSpaceOnUse" x1="10.16" y1="27" x2="87.68" y2="23.62">
          <stop className="orbit-s0" offset="0%" />
          <stop className="orbit-s1" offset="42%" />
          <stop className="orbit-s2" offset="100%" />
        </linearGradient>
      </defs>
      <circle className="orbit-track" cx="50" cy="50" r="46" />
      <g className="orbit-rotor">
        <path
          className="orbit-glow"
          d="M10.16 27 A46 46 0 0 1 87.68 23.62"
          fill="none"
          stroke="url(#orbit-glass)"
          strokeWidth="7"
          strokeLinecap="round"
        />
        <path
          className="orbit-comet"
          d="M10.16 27 A46 46 0 0 1 87.68 23.62"
          fill="none"
          stroke="url(#orbit-glass)"
          strokeWidth="3"
          strokeLinecap="round"
        />
      </g>
    </svg>
  );
}
