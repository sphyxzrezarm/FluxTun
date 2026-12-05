export function formatTotal(bytes: number): string {
  const value = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  if (value < 1024) return `${Math.round(value)} B`;
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KB`;
  if (value < 1024 * 1024 * 1024) return `${(value / 1024 / 1024).toFixed(2)} MB`;
  return `${(value / 1024 / 1024 / 1024).toFixed(2)} GB`;
}

export function formatRate(bytes: number): string {
  const value = Number.isFinite(bytes) && bytes > 0 ? bytes : 0;
  if (value < 1024) return `${Math.round(value)} B/s`;
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(1)} KB/s`;
  return `${(value / 1024 / 1024).toFixed(2)} MB/s`;
}

export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  return [hours, minutes, seconds].map((part) => String(part).padStart(2, "0")).join(":");
}

export function pingTone(ms: number | null | undefined): "none" | "good" | "mid" | "slow" | "bad" {
  if (ms == null) return "none";
  if (ms <= 0) return "bad";
  if (ms < 80) return "good";
  if (ms < 160) return "mid";
  if (ms < 300) return "slow";
  return "bad";
}

export function formatPing(ms: number | null | undefined): string {
  if (ms == null) return "—";
  if (ms <= 0) return "×";
  return `${ms} ms`;
}

/** Regional-indicator pair (🇩🇪) becomes the ISO code (DE). */
export function countryCode(flag: string): string {
  const letters = [...flag]
    .map((char) => char.codePointAt(0) ?? 0)
    .filter((code) => code >= 0x1f1e6 && code <= 0x1f1ff)
    .map((code) => String.fromCharCode(code - 0x1f1e6 + 65));
  return letters.join("") || "—";
}

/** ISO 3166-1 alpha-2 from a flag emoji or an existing two-letter code. */
export function isoCountryCode(value: string): string {
  const fromEmoji = countryCode(value);
  if (fromEmoji !== "—") {
    return fromEmoji;
  }
  const upper = value.trim().toUpperCase();
  return /^[A-Z]{2}$/.test(upper) ? upper : "";
}

/** Flag emoji is shown in the badge. Windows draws it as a letter pair, so the name must not repeat it. */
export function displayName(name: string): string {
  const cleaned = name.replace(/\p{Regional_Indicator}{2}\s*/gu, " ").replace(/\s+/g, " ").trim();
  return cleaned || name;
}
