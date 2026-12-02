import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

export type GlassOption = { value: string; label: string; hint?: string };

const MENU_MIN_W = 260;
const MENU_MAX_W = 320;
const MENU_MAX_H = 224;
const GAP = 6;
const VIEW_MARGIN = 8;

type MenuSide = "up" | "down";

function menuMetrics(trigger: DOMRect, side: MenuSide) {
  const spaceBelow = window.innerHeight - trigger.bottom - VIEW_MARGIN;
  const spaceAbove = trigger.top - VIEW_MARGIN;
  const space = side === "down" ? spaceBelow : spaceAbove;
  const maxHeight = Math.min(MENU_MAX_H, Math.max(96, space - GAP));
  const width = Math.min(MENU_MAX_W, Math.max(MENU_MIN_W, trigger.width));
  let left = trigger.right - width;
  left = Math.max(VIEW_MARGIN, Math.min(left, window.innerWidth - width - VIEW_MARGIN));
  const top = side === "down" ? trigger.bottom + GAP : undefined;
  const bottom = side === "up" ? window.innerHeight - trigger.top + GAP : undefined;
  return { left, width, maxHeight, top, bottom };
}

function pickSide(trigger: DOMRect, prefer: "up" | "down" | "auto"): MenuSide {
  if (prefer === "up") return "up";
  if (prefer === "down") return "down";
  const below = window.innerHeight - trigger.bottom;
  const above = trigger.top;
  if (below >= MENU_MAX_H + GAP || below >= above) return "down";
  return "up";
}

export function GlassSelect({
  value,
  options,
  onChange,
  ariaLabel,
  menu = "auto",
  wide,
}: {
  value: string;
  options: GlassOption[];
  onChange: (value: string) => void;
  ariaLabel: string;
  menu?: "up" | "down" | "auto";
  wide?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const menuRef = useRef<HTMLUListElement>(null);
  const listId = useId();
  const [side, setSide] = useState<MenuSide>("down");
  const [layout, setLayout] = useState<ReturnType<typeof menuMetrics> | null>(null);
  const current = options.find((option) => option.value === value) ?? options[0];

  useLayoutEffect(() => {
    if (!open || !root.current) return;
    const trigger = root.current.getBoundingClientRect();
    const nextSide = pickSide(trigger, menu);
    setSide(nextSide);
    setLayout(menuMetrics(trigger, nextSide));
  }, [open, menu, options.length]);

  useEffect(() => {
    if (!open) return;
    const close = (event: PointerEvent) => {
      const target = event.target as Node;
      if (root.current?.contains(target) || menuRef.current?.contains(target)) return;
      setOpen(false);
    };
    const onResize = () => {
      if (!root.current) return;
      const trigger = root.current.getBoundingClientRect();
      const nextSide = pickSide(trigger, menu);
      setSide(nextSide);
      setLayout(menuMetrics(trigger, nextSide));
    };
    document.addEventListener("pointerdown", close);
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onResize, true);
    return () => {
      document.removeEventListener("pointerdown", close);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onResize, true);
    };
  }, [open, menu]);

  return (
    <div ref={root} className={wide ? "glass-select wide" : "glass-select"}>
      <button
        type="button"
        className="glass-select-trigger"
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => setOpen((next) => !next)}
      >
        <span className="truncate">{current?.label}</span>
        <svg viewBox="0 0 20 20" className={open ? "chev open" : "chev"} aria-hidden="true">
          <path d="M5 7.5 10 12.5 15 7.5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      </button>
      {open && layout
        ? createPortal(
            <ul
              id={listId}
              ref={menuRef}
              role="listbox"
              className={`glass-menu glass-menu-floating glass-menu-scroll${side === "up" ? " up" : " down"}`}
              style={{
                position: "fixed",
                left: layout.left,
                width: layout.width,
                maxHeight: layout.maxHeight,
                top: layout.top,
                bottom: layout.bottom,
                zIndex: 5000,
              }}
            >
              {options.map((option) => (
                <li key={option.value}>
                  <button
                    type="button"
                    role="option"
                    aria-selected={option.value === value}
                    className={option.value === value ? "glass-option active" : "glass-option"}
                    onClick={() => {
                      onChange(option.value);
                      setOpen(false);
                    }}
                  >
                    <span className="glass-option-label">{option.label}</span>
                    {option.hint ? <span className="glass-option-hint">{option.hint}</span> : null}
                  </button>
                </li>
              ))}
            </ul>,
            document.body,
          )
        : null}
    </div>
  );
}