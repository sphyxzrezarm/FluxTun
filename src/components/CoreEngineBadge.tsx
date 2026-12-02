import { coreEngineBadgeLabel } from "../lib/coreEngine";
import type { Language } from "../types";

export function CoreEngineBadge({ lang, engine }: { lang: Language; engine: "sing-box" | "xray" }) {
  return (
    <span className={`core-engine-badge ${engine === "xray" ? "xray" : "sing-box"}`} title={coreEngineBadgeLabel(lang, engine)}>
      {coreEngineBadgeLabel(lang, engine)}
    </span>
  );
}