const CODE_MAP: Record<string, string> = {
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  Space: "Space",
  Tab: "Tab",
};

const MODIFIER_CODES = new Set([
  "ControlLeft",
  "ControlRight",
  "ShiftLeft",
  "ShiftRight",
  "AltLeft",
  "AltRight",
  "MetaLeft",
  "MetaRight",
]);

export function keyFromCode(code: string): string | null {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3);
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  if (/^F([1-9]|1[0-2])$/.test(code)) return code;
  return CODE_MAP[code] ?? null;
}

function isFunctionKey(key: string): boolean {
  return /^F([1-9]|1[0-2])$/.test(key);
}

export function hotkeyFromEvent(event: KeyboardEvent): string | null {
  if (MODIFIER_CODES.has(event.code)) return null;
  if (event.key === "Control" || event.key === "Shift" || event.key === "Alt" || event.key === "Meta") return null;
  const key = keyFromCode(event.code);
  if (!key) return null;
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("Ctrl");
  if (event.altKey) parts.push("Alt");
  if (event.shiftKey) parts.push("Shift");
  if (event.metaKey) parts.push("Win");
  if (parts.length === 0 && !isFunctionKey(key)) return null;
  parts.push(key);
  return parts.join("+");
}

export function normalizeHotkey(spec: string): string {
  const parts = spec
    .split("+")
    .map((part) => part.trim())
    .filter(Boolean)
    .map((token) => {
      const lower = token.toLowerCase();
      if (lower === "ctrl" || lower === "control") return "Ctrl";
      if (lower === "alt") return "Alt";
      if (lower === "shift") return "Shift";
      if (lower === "win" || lower === "meta" || lower === "super") return "Win";
      if (lower === "space") return "Space";
      if (lower === "tab") return "Tab";
      if (token === "~") return "`";
      if (/^f([1-9]|1[0-2])$/i.test(token)) return token.toUpperCase();
      if (token.length === 1 && /[a-z]/i.test(token)) return token.toUpperCase();
      return token;
    });
  return parts.join("+");
}

export function hotkeyMatches(event: KeyboardEvent, spec: string): boolean {
  const pressed = hotkeyFromEvent(event);
  if (!pressed) return false;
  return normalizeHotkey(pressed) === normalizeHotkey(spec);
}
