import { useEffect, useRef } from "react";
import { isSuspended, subscribePresence } from "../lib/presence";
import type { Theme } from "../types";

type Flake = {
  x: number;
  y: number;
  r: number;
  speed: number;
  drift: number;
  phase: number;
  opacity: number;
};

function createFlake(width: number, height: number, randomY: boolean): Flake {
  return {
    x: Math.random() * width,
    y: randomY ? Math.random() * height : -8 - Math.random() * 40,
    r: 1.5 + Math.random() * 2.5,
    speed: 0.4 + Math.random() * 0.8,
    drift: 0.25 + Math.random() * 0.55,
    phase: Math.random() * Math.PI * 2,
    opacity: 0.18 + Math.random() * 0.47,
  };
}

function flakeColor(theme: Theme, opacity: number): string {
  if (theme === "light") {
    return `rgba(148, 163, 184, ${opacity.toFixed(3)})`;
  }
  return `rgba(255, 255, 255, ${opacity.toFixed(3)})`;
}

export function SnowfallOverlay({ theme }: { theme: Theme }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const context = canvas.getContext("2d");
    if (!context) return;

    let width = 0;
    let height = 0;
    let frame = 0;
    let last = 0;
    let running = false;
    const flakes: Flake[] = [];

    const resize = () => {
      const dpr = window.devicePixelRatio || 1;
      width = window.innerWidth;
      height = window.innerHeight;
      canvas.width = Math.max(1, Math.floor(width * dpr));
      canvas.height = Math.max(1, Math.floor(height * dpr));
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
      context.setTransform(dpr, 0, 0, dpr, 0, 0);
      const target = width < 900 ? 45 : 55;
      while (flakes.length < target) flakes.push(createFlake(width, height, true));
      if (flakes.length > target) flakes.length = target;
    };

    const draw = (time: number) => {
      if (!running) return;
      frame = window.requestAnimationFrame(draw);
      if (time - last < 1000 / 40) return;
      last = time;
      context.clearRect(0, 0, width, height);
      for (const flake of flakes) {
        flake.phase += 0.008 + flake.drift * 0.004;
        flake.y += flake.speed;
        flake.x += Math.sin(flake.phase) * flake.drift;
        if (flake.y - flake.r > height) {
          flake.y = -flake.r - Math.random() * 24;
          flake.x = Math.random() * width;
        }
        if (flake.x < -10) flake.x = width + 10;
        if (flake.x > width + 10) flake.x = -10;
        context.beginPath();
        context.fillStyle = flakeColor(theme, flake.opacity);
        context.arc(flake.x, flake.y, flake.r, 0, Math.PI * 2);
        context.fill();
      }
    };

    const start = () => {
      if (running) return;
      running = true;
      last = performance.now();
      frame = window.requestAnimationFrame(draw);
    };

    const stop = () => {
      running = false;
      window.cancelAnimationFrame(frame);
    };

    const onVisibility = () => {
      if (document.hidden || isSuspended()) stop();
      else start();
    };

    resize();
    onVisibility();
    window.addEventListener("resize", resize);
    document.addEventListener("visibilitychange", onVisibility);
    const unsub = subscribePresence(onVisibility);

    return () => {
      stop();
      unsub();
      window.removeEventListener("resize", resize);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [theme]);

  return <canvas ref={canvasRef} className="fixed inset-0 pointer-events-none z-0" aria-hidden="true" />;
}
