import { useEffect, useState } from "react";
import { emit } from "@tauri-apps/api/event";
import { Check } from "lucide-react";
import { invoke } from "../lib/api";
import { writeStoredTheme } from "../lib/theme";
import { GlassSelect } from "./GlassSelect";
import { Switch } from "./Switch";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";
import type { Accent, Language, Settings, Theme } from "../types";

const accents: Array<{ id: Accent; color: string }> = [
  { id: "violet", color: "#8b7cff" },
  { id: "cyan", color: "#22d3ee" },
  { id: "mint", color: "#34d399" },
  { id: "rose", color: "#fb7185" },
  { id: "amber", color: "#fbbf24" },
];

export function SettingsView() {
  const settings = useApp((store) => store.state.settings);
  const patch = useApp((store) => store.patchSettings);
  const setTab = useApp((store) => store.setTab);
  const connection = useApp((store) => store.state.connection);
  const lang = settings.language;
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="px-4 pb-2 text-lg font-semibold">{t(lang, "settings")}</div>
      <div className="settings">
        <section className="setting glass">
          <Switch label={t(lang, "autostart")} on={settings.autostart} onChange={(autostart) => void patch({ autostart })} />
        </section>
        <section className="setting glass">
          <Switch label={t(lang, "subscriptionAutoUpdate")} on={settings.subscriptionAutoUpdate !== false} onChange={(subscriptionAutoUpdate) => void patch({ subscriptionAutoUpdate })} />
        </section>
        <section className="setting glass">
          <Switch label={t(lang, "connectOnStartup")} on={settings.autoConnect} onChange={(autoConnect) => void patch({ autoConnect })} />
        </section>
        <section className="setting glass">
          <Switch label={t(lang, "closeToTray")} on={settings.closeToTray} onChange={(closeToTray) => void patch({ closeToTray })} />
        </section>
        <section className="setting glass">
          <div className="mb-2 text-sm font-medium">{t(lang, "overlayTitle")}</div>
          <Switch
            label={t(lang, "overlayShow")}
            on={settings.overlayEnabled}
            onChange={() => {
              void invoke("set_overlay_visible", { visible: !settings.overlayEnabled });
            }}
          />
          <div className="mb-2 mt-3 text-sm" style={{ color: "var(--muted)" }}>{t(lang, "overlayHotkey")}</div>
          <OverlayHotkey value={settings.overlayHotkey || "Alt+V"} lang={lang} onSave={(overlayHotkey) => void patch({ overlayHotkey })} />
        </section>
        <section className="setting glass core-engine-setting">
          <div className="mb-2 text-sm font-medium">{t(lang, "coreEngine")}</div>
          <GlassSelect
            ariaLabel={t(lang, "coreEngine")}
            value={settings.coreEngine || "auto"}
            onChange={(coreEngine) => void patch({ coreEngine: coreEngine as Settings["coreEngine"] })}
            options={[
              { value: "auto", label: t(lang, "coreAuto"), hint: t(lang, "coreAutoHint") },
              { value: "sing-box", label: t(lang, "coreSingBox"), hint: t(lang, "coreSingBoxHint") },
              { value: "xray", label: t(lang, "coreXray"), hint: t(lang, "coreXrayHint") },
            ]}
          />
        </section>
        <section className="setting glass">
          <Switch label={t(lang, "bypassRu")} on={settings.bypassRu} onChange={(bypassRu) => void patch({ bypassRu })} />
          <button className="text-btn mt-2" onClick={() => setTab("routing")}>{t(lang, "openRouting")}</button>
        </section>
        <section className="setting glass theme-setting">
          <div className="mb-2 text-sm" style={{ color: "var(--muted)" }}>{t(lang, "theme")}</div>
          <div className="seg">
            {(["dark", "light", "monochrome"] as Theme[]).map((theme) => (
              <button
                key={theme}
                className={settings.theme === theme ? "active" : ""}
                onClick={() => {
                  writeStoredTheme(theme);
                  void emit("theme-changed", theme);
                  void patch({ theme });
                }}
              >
                {theme === "dark" ? t(lang, "themeDark") : theme === "light" ? t(lang, "themeLight") : t(lang, "themeMono")}
              </button>
            ))}
          </div>
        </section>
        {settings.theme !== "monochrome" ? (
          <section className="setting glass">
            <div className="mb-2 text-sm" style={{ color: "var(--muted)" }}>{t(lang, "accent")}</div>
            <div className="swatches">
              {accents.map((accent) => {
                const active = settings.accent === accent.id;
                const light = settings.theme === "light";
                return (
                  <button
                    key={accent.id}
                    type="button"
                    className={[
                      "swatch relative transition-transform",
                      active ? "scale-110" : "",
                      active && light ? "ring-2 ring-slate-900/80 ring-offset-2 ring-offset-white" : "",
                      active && !light ? "ring-2 ring-white ring-offset-2 ring-offset-[#141824]" : "",
                    ]
                      .filter(Boolean)
                      .join(" ")}
                    style={{ background: accent.color }}
                    aria-label={accent.id}
                    aria-pressed={active}
                    onClick={() => void patch({ accent: accent.id })}
                  >
                    {active ? <Check className="absolute inset-0 m-auto h-3.5 w-3.5 text-white stroke-[3]" aria-hidden /> : null}
                  </button>
                );
              })}
            </div>
          </section>
        ) : null}
        <section className="setting glass">
          <div className="mb-2 text-sm" style={{ color: "var(--muted)" }}>{t(lang, "pingCheck")}</div>
          <GlassSelect
            ariaLabel={t(lang, "pingMethod")}
            value={settings.pingMethod}
            onChange={(pingMethod) => void patch({ pingMethod: pingMethod as Settings["pingMethod"] })}
            options={[
              { value: "url", label: t(lang, "pingUrlMode") },
              { value: "tcp", label: t(lang, "pingTcp") },
              { value: "icmp", label: t(lang, "pingIcmp") },
            ]}
          />
          {settings.pingMethod === "url" ? (
            <label className="mt-3 block">
              <span className="mb-2 block text-sm" style={{ color: "var(--muted)" }}>{t(lang, "pingUrl")}</span>
              <div className="flex gap-2">
                <input
                  className="search flex-1"
                  value={settings.pingUrl}
                  spellCheck={false}
                  onChange={(event) => void patch({ pingUrl: event.target.value })}
                />
                <button type="button" className="text-btn" onClick={() => void patch({ pingUrl: "http://gstatic.com" })}>
                  {t(lang, "pingReset")}
                </button>
              </div>
            </label>
          ) : null}
        </section>
        <section className="setting glass">
          <div className="mb-2 text-sm" style={{ color: "var(--muted)" }}>{t(lang, "language")}</div>
          <div className="seg">
            {(["ru", "en"] as Language[]).map((language) => (
              <button key={language} className={settings.language === language ? "active" : ""} onClick={() => void patch({ language })}>
                {language === "ru" ? "Русский" : "English"}
              </button>
            ))}
          </div>
        </section>
        <p className="px-1 text-xs" style={{ color: "var(--faint)" }}>
          {connection.isAdmin ? t(lang, "adminOn") : t(lang, "adminOff")}
          {connection.coreFound ? "" : ` · ${t(lang, "coreMissing")}`}
        </p>
      </div>
    </div>
  );
}

function hotkeyToken(event: KeyboardEvent): string | null {
  if (event.key === " " || event.code === "Space") return "Space";
  if (event.key === "Tab") return "Tab";
  if (event.key === "`" || event.key === "~") return "~";
  const key = event.key.length === 1 ? event.key.toUpperCase() : event.key;
  if (/^[A-Z0-9]$/.test(key) || /^F(?:[1-9]|1[0-2])$/.test(key)) return key;
  return null;
}

function OverlayHotkey({ value, lang, onSave }: { value: string; lang: Language; onSave: (hotkey: string) => void }) {
  const [listening, setListening] = useState(false);

  useEffect(() => {
    void invoke("set_hotkey_recording", { recording: listening });
    return () => {
      void invoke("set_hotkey_recording", { recording: false });
    };
  }, [listening]);

  useEffect(() => {
    if (!listening) return;
    const onKey = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopImmediatePropagation();
      if (event.key === "Escape") {
        void invoke("set_hotkey_recording", { recording: false });
        setListening(false);
        return;
      }
      if (event.key === "Control" || event.key === "Shift" || event.key === "Alt" || event.key === "Meta") return;
      const parts: string[] = [];
      if (event.ctrlKey) parts.push("Ctrl");
      if (event.altKey) parts.push("Alt");
      if (event.shiftKey) parts.push("Shift");
      if (event.metaKey) parts.push("Win");
      if (parts.length === 0) return;
      const key = hotkeyToken(event);
      if (!key) return;
      parts.push(key);
      void invoke("set_hotkey_recording", { recording: false });
      setListening(false);
      onSave(parts.join("+"));
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [listening, onSave]);

  return (
    <button
      type="button"
      className="search w-full text-left"
      onClick={() => {
        void invoke("set_hotkey_recording", { recording: true });
        setListening(true);
      }}
    >
      {listening ? t(lang, "overlayListening") : value}
    </button>
  );
}

