const RELEASE_CHANNEL_KEY = "fluxtun.releaseChannel";

export function normalizeAppVersion(version: string): string {
  return version.trim().replace(/^v/i, "");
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
