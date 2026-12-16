const RELEASE_CHANNEL_KEY = "fluxtun.releaseChannel";

export function normalizeAppVersion(version: string): string {
  return version.trim().replace(/^v/i, "");
}

export function parseAppVersion(version: string): [number, number, number, number] {
  const raw = normalizeAppVersion(version).split("+")[0] ?? "";
  const parts = [0, 0, 0];
  let index = 0;
  let current = 0;
  let digits = false;
  let suffix = 0;
  for (const ch of raw) {
    if (ch >= "0" && ch <= "9") {
      digits = true;
      current = current * 10 + (ch.charCodeAt(0) - 48);
      continue;
    }
    if (ch === "." || ch === "-") {
      if (digits && index < 3) {
        parts[index] = current;
        index += 1;
      }
      current = 0;
      digits = false;
      continue;
    }
    if (/[a-z]/i.test(ch)) {
      if (digits && index < 3) {
        parts[index] = current;
        index += 1;
      }
      const code = ch.toLowerCase().charCodeAt(0);
      if (code >= 97 && code <= 122) suffix = code - 96;
      break;
    }
  }
  if (digits && index < 3) parts[index] = current;
  return [parts[0], parts[1], parts[2], suffix];
}

export function versionIsNewer(latest: string, current: string): boolean {
  const left = parseAppVersion(latest);
  const right = parseAppVersion(current);
  for (let index = 0; index < 4; index += 1) {
    if (left[index] !== right[index]) return left[index] > right[index];
  }
  return false;
}

export function formatAppVersion(version: string, isBeta: boolean): string {
  const label = `v${normalizeAppVersion(version)}`;
  return isBeta ? `${label} (Beta)` : label;
}

export function sameAppVersion(left: string, right: string): boolean {
  return normalizeAppVersion(left) === normalizeAppVersion(right);
}

interface ReleaseChannelCache {
  version: string;
  isBeta: boolean;
}

export function readCachedBeta(version: string): boolean {
  const current = normalizeAppVersion(version);
  try {
    const raw = window.localStorage.getItem(RELEASE_CHANNEL_KEY);
    if (!raw) return false;
    const parsed = JSON.parse(raw) as Partial<ReleaseChannelCache>;
    if (typeof parsed.version !== "string" || typeof parsed.isBeta !== "boolean") {
      window.localStorage.removeItem(RELEASE_CHANNEL_KEY);
      return false;
    }
    if (normalizeAppVersion(parsed.version) !== current) {
      window.localStorage.removeItem(RELEASE_CHANNEL_KEY);
      return false;
    }
    return parsed.isBeta;
  } catch {
    return false;
  }
}

export function writeCachedBeta(version: string, isBeta: boolean): void {
  try {
    const payload: ReleaseChannelCache = { version: normalizeAppVersion(version), isBeta };
    window.localStorage.setItem(RELEASE_CHANNEL_KEY, JSON.stringify(payload));
  } catch {
    return;
  }
}
