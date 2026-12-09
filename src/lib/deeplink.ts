export type UnwrapResult = { ok: true; text: string } | { ok: false; reason: "happ-crypt" };

type Extracted = { ok: true; text: string | null } | { ok: false; reason: "happ-crypt" };

const EXTERNAL = [
  "incy",
  "v2raytun",
  "streisand",
  "hiddify",
  "clash",
  "clashmeta",
  "happ",
  "sub",
  "shadowrocket",
  "nekobox",
];

const MARKS = [
  "hysteria2://",
  "shadowrocket://",
  "clashmeta://",
  "v2raytun://",
  "streisand://",
  "nekobox://",
  "hiddify://",
  "https://",
  "vmess://",
  "trojan://",
  "vless://",
  "http://",
  "incy://",
  "happ://",
  "hy2://",
  "sub://",
  "ss://",
];

export function unwrapExternalSubscriptionLink(input: string): UnwrapResult {
  return unwrapDepth(input.trim().replace(/^\uFEFF/, ""), 0);
}

function unwrapDepth(input: string, depth: number): UnwrapResult {
  if (depth > 8) return { ok: true, text: input };
  const next = extractExternal(input);
  if (!next.ok) return next;
  if (next.text === null || next.text.trim() === input) return { ok: true, text: input };
  return unwrapDepth(next.text.trim(), depth + 1);
}

function extractExternal(input: string): Extracted {
  const split = splitExternalScheme(input);
  if (!split) return { ok: true, text: null };
  const { scheme, rest } = split;
  if (scheme === "happ") return extractHapp(rest);
  if (scheme === "sub") return { ok: true, text: materialize(rest) };
  if (
    scheme === "incy" ||
    scheme === "v2raytun" ||
    scheme === "streisand" ||
    scheme === "hiddify" ||
    scheme === "clash" ||
    scheme === "clashmeta" ||
    scheme === "shadowrocket" ||
    scheme === "nekobox"
  ) {
    return { ok: true, text: extractWrapped(scheme, rest) };
  }
  return { ok: true, text: null };
}

function splitExternalScheme(input: string): { scheme: string; rest: string } | null {
  const index = input.indexOf("://");
  if (index <= 0) return null;
  const scheme = input.slice(0, index).toLowerCase();
  if (scheme.split("").some((ch) => ch === "/" || /\s/.test(ch))) return null;
  if (!EXTERNAL.includes(scheme)) return null;
  return { scheme, rest: input.slice(index + 3) };
}

function extractHapp(rest: string): Extracted {
  const fromQuery = queryParam(rest, "url");
  if (fromQuery) {
    const found = materialize(fromQuery);
    if (found) return { ok: true, text: found };
  }
  const crypt = happCryptPayload(rest);
  if (crypt !== null) {
    const found = materialize(crypt);
    if (found) return { ok: true, text: found };
    return { ok: false, reason: "happ-crypt" };
  }
  const payload = actionPayload(rest, ["add", "import"]);
  if (payload !== null) {
    const found = materialize(payload);
    if (found) return { ok: true, text: found };
  }
  return { ok: true, text: null };
}

function happCryptPayload(rest: string): string | null {
  const body = rest.replace(/^\/+/, "");
  const lower = body.toLowerCase();
  for (const name of ["crypt4", "crypt3", "crypt2", "crypt"]) {
    if (!lower.startsWith(name)) continue;
    const after = lower.slice(name.length);
    if (after.length === 0 || after.startsWith("/")) {
      return body.slice(name.length).replace(/^\/+/, "");
    }
  }
  return null;
}

function extractWrapped(scheme: string, rest: string): string | null {
  const direct = queryParam(rest, "url");
  if (direct) return materialize(direct) ?? direct;
  const actions =
    scheme === "incy"
      ? ["import", "add", "sub"]
      : scheme === "v2raytun" || scheme === "streisand"
        ? ["import"]
        : scheme === "hiddify"
          ? ["import", "install-config"]
          : scheme === "clash" || scheme === "clashmeta"
            ? ["install-config"]
            : scheme === "shadowrocket"
              ? ["add"]
              : scheme === "nekobox"
                ? ["import", "add", "install"]
                : [];
  const payload = actionPayload(rest, actions) ?? rest;
  const nested = queryParam(payload, "url");
  if (nested) return materialize(nested) ?? nested;
  return materialize(payload);
}

function actionPayload(rest: string, actions: string[]): string | null {
  const body = rest.replace(/^\/+/, "");
  const lower = body.toLowerCase();
  for (const action of actions) {
    if (!lower.startsWith(action.toLowerCase())) continue;
    const after = body.slice(action.length);
    if (after.length === 0) return "";
    if (after.startsWith("/")) return after.slice(1);
    if (after.startsWith("?")) return after;
  }
  return body;
}

function materialize(payload: string): string | null {
  const decoded = percentDecodeRepeat(payload.trim());
  const direct = usefulSlice(decoded);
  if (direct) return direct;
  const query = queryParam(decoded, "url") ?? queryParam(payload, "url");
  if (query) return materialize(query) ?? query;
  const text = decodeBase64(decoded) ?? decodeBase64(payload.trim());
  if (!text) return null;
  return usefulSlice(percentDecodeRepeat(text.trim()));
}

function usefulSlice(text: string): string | null {
  const trimmed = text.trim();
  if (!trimmed) return null;
  const lower = trimmed.toLowerCase();
  if (MARKS.some((mark) => lower.startsWith(mark))) return trimmed;
  let at = -1;
  for (const mark of MARKS) {
    const index = lower.indexOf(mark);
    if (index >= 0 && (at < 0 || index < at)) at = index;
  }
  return at >= 0 ? trimmed.slice(at).trim() : null;
}

function queryParam(input: string, name: string): string | null {
  const queryIndex = input.indexOf("?");
  if (queryIndex < 0) return null;
  const query = input.slice(queryIndex + 1).split("#")[0] ?? "";
  const value = new URLSearchParams(query).get(name)?.trim() ?? "";
  return value || null;
}

function percentDecodeRepeat(value: string): string {
  let current = value.trim();
  for (let i = 0; i < 3; i += 1) {
    if (!current.includes("%")) break;
    try {
      const next = decodeURIComponent(current);
      if (next === current) break;
      current = next;
    } catch {
      break;
    }
  }
  return current;
}

function decodeBase64(value: string): string | null {
  const compact = value.replace(/\s/g, "");
  if (compact.length < 8) return null;
  const normalized = compact.replace(/-/g, "+").replace(/_/g, "/");
  const pad = normalized.length % 4 === 0 ? "" : "=".repeat(4 - (normalized.length % 4));
  try {
    const binary = atob(normalized + pad);
    const bytes = Uint8Array.from(binary, (char) => char.charCodeAt(0));
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return null;
  }
}

export function isPlainSubscriptionUrl(value: string): boolean {
  const trimmed = value.trim();
  if (!trimmed || trimmed.includes("\n")) return false;
  const lower = trimmed.toLowerCase();
  if (!lower.startsWith("http://") && !lower.startsWith("https://")) return false;
  return !["vless://", "vmess://", "trojan://", "ss://", "hy2://", "hysteria2://"].some((scheme) =>
    lower.includes(scheme),
  );
}

export function containsShareLink(value: string): boolean {
  const lower = value.toLowerCase();
  return ["vless://", "vmess://", "trojan://", "ss://", "hy2://", "hysteria2://"].some((scheme) =>
    lower.includes(scheme),
  );
}
