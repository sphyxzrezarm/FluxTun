import { useEffect, useId, useRef, useState } from "react";

export type GlassOption = {
  value: string;
  label: string;
  swatch?: string;
};

type Props = {
  value: string;
  options: GlassOption[];
  onChange: (value: string) => void;
  menu?: "up" | "down";
  ariaLabel: string;
};

export function GlassSelect({ value, options, onChange, menu = "down", ariaLabel }: Props) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const listId = useId();
  const current = options.find((option) => option.value === value) ?? options[0];

  useEffect(() => {
    if (!open) return;
    const close = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", close);
    return () => document.removeEventListener("pointerdown", close);
  }, [open]);

  return (
    <div ref={root} className="glass-select relative z-30 pointer-events-auto">
      <button
        type="button"
        className="glass-select-trigger w-full h-full cursor-pointer flex items-center"
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={listId}
        onClick={() => setOpen((value) => !value)}
      >
        <span className="glass-select-value">
          {current?.swatch && <i className="swatch" style={{ background: current.swatch }} />}
          {current?.label}
        </span>
        <svg viewBox="0 0 20 20" className={open ? "chev open" : "chev"} aria-hidden="true">
          <path d="M5 7.5 10 12.5 15 7.5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      </button>
      {open && (
        <ul id={listId} role="listbox" className={menu === "up" ? "glass-menu up relative z-[100] pointer-events-auto" : "glass-menu relative z-[100] pointer-events-auto"}>
          {options.map((option) => {
            const active = option.value === value;
            return (
              <li key={option.value} role="presentation">
                <button
                  type="button"
                  role="option"
                  aria-selected={active}
                  className={active ? "glass-option active w-full h-full cursor-pointer flex items-center" : "glass-option w-full h-full cursor-pointer flex items-center"}
                  onClick={() => {
                    onChange(option.value);
                    setOpen(false);
                  }}
                >
                  {option.swatch && <i className="swatch" style={{ background: option.swatch }} />}
                  <span>{option.label}</span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
