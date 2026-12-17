import { useEffect, useRef, useState } from "react";
import { emit } from "@tauri-apps/api/event";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { Check, Snowflake } from "lucide-react";
import { invoke } from "../lib/api";
import { isTauri } from "../lib/tauri";
import { hotkeyFromEvent } from "../lib/hotkey";
import { writeStoredTheme } from "../lib/theme";
import { readSnowfall, writeSnowfall } from "../lib/snowfall";
import { AppVersion } from "./AppVersion";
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
  const connection = useApp((store) => store.state.connection);
  const appVersion = useApp((store) => store.state.appVersion);
  const isBeta = useApp((store) => store.isBeta);
  const setTab = useApp((store) => store.setTab);
  const lang = settings.language;

  const [updateState, setUpdateState] = useState<"idle" | "checking" | "current" | "available" | "error">("idle");
  const [update, setUpdate] = useState<{ version: string; body: string } | null>(null);
  const [progress, setProgress] = useState<{ downloaded: number; total: number } | null>(null);
  const [installing, setInstalling] = useState(false);
  const [snowfall, setSnowfall] = useState<boolean>(readSnowfall);
  const pendingUpdate = useRef<Update | null>(null);

  const checkUpdates = async () => {
    setUpdateState("checking");
    setUpdate(null);
    setProgress(null);
    const channel = useApp.getState().refreshReleaseChannel();
    try {
      if (!isTauri()) {
        setUpdateState("current");
        return;
      }
      const found = await check();
      if (!found) {
        pendingUpdate.current?.close();
        pendingUpdate.current = null;
        setUpdateState("current");
        return;
      }
      pendingUpdate.current?.close();
      pendingUpdate.current = found;
      setUpdate({ version: found.version, body: found.body ?? "" });
      setUpdateState("available");
    } catch {
      setUpdateState("error");
    } finally {
      await channel;
    }
  };

  const installUpdate = async () => {
    const found = pendingUpdate.current;
    if (!found) return;
    setInstalling(true);
    setProgress({ downloaded: 0, total: 0 });
    let downloaded = 0;
    try {
      await found.download((event) => {
        if (event.event === "Started") {
          setProgress({ downloaded: 0, total: event.data.contentLength ?? 0 });
        } else if (event.event === "Progress") {
          downloaded += event.data.chunkLength;
          setProgress((current) => ({ downloaded, total: current?.total ?? 0 }));
        } else if (event.event === "Finished") {
          setProgress((current) => ({
            downloaded: current?.total || downloaded,
            total: current?.total ?? downloaded,
          }));
        }
      });
      await invoke("prepare_update");
      await found.install();
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } catch {
      setInstalling(false);
      setUpdateState("error");
    }
  };

  const percent = progress && progress.total > 0 ? Math.min(100, Math.round((progress.downloaded / progress.total) * 100)) : null;
  const downloadedMb = progress ? (progress.downloaded / 1048576).toFixed(1) : "0";
  const totalMb = progress && progress.total > 0 ? (progress.total / 1048576).toFixed(1) : null;
  const finished = progress !== null && progress.total > 0 && progress.downloaded >= progress.total;

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="px-4 pb-2">
        <div className="text-[24px] font-bold leading-[1.2] tracking-[-0.025em]">{t(lang, "settings")}</div>
      </div>
      <div className="list">
        <section>
          <div className="settings-section-title px-1 pb-2 text-[12px] font-semibold leading-[1.3] tracking-[-0.005em]" style={{ color: "var(--muted)", opacity: 0.85 }}>
            {lang === "ru" ? "Внешний вид" : "Appearance"}
          </div>
          <div className="settings-card rounded-[18px] overflow-hidden">
            <div className="settings-row px-4 py-3.5">
              <div className="mb-2 text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">{t(lang, "theme")}</div>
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
            </div>
            {settings.theme !== "monochrome" ? (
              <>
                <div className="settings-divider ml-4 mr-0" />
                <div className="settings-row px-4 py-3.5">
                  <div className="mb-2 text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">{t(lang, "accent")}</div>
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
                          ].filter(Boolean).join(" ")}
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
                </div>
              </>
            ) : null}
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <div className="mb-2 text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">{t(lang, "language")}</div>
              <div className="seg">
                {(["ru", "en"] as Language[]).map((language) => (
                  <button key={language} className={settings.language === language ? "active" : ""} onClick={() => void patch({ language })}>
                    {language === "ru" ? "Русский" : "English"}
                  </button>
                ))}
              </div>
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <div className="mb-2 flex items-center gap-2 text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">
                <Snowflake className="h-4 w-4 shrink-0" style={{ color: "var(--muted)" }} />
                <span>{lang === "ru" ? "Снежинки на фоне" : "Background snowflakes"}</span>
              </div>
              <Switch
                label={lang === "ru" ? "Плавный снегопад на фоне окна приложения" : "Gentle falling snow effect in the background"}
                on={snowfall}
                onChange={(value) => {
                  setSnowfall(value);
                  writeSnowfall(value);
                }}
              />
            </div>
          </div>
        </section>

        <section>
          <div className="settings-section-title px-1 pb-2 text-[12px] font-semibold leading-[1.3] tracking-[-0.005em]" style={{ color: "var(--muted)", opacity: 0.85 }}>
            {lang === "ru" ? "Поведение и сеть" : "Behavior & network"}
          </div>
          <div className="settings-card rounded-[18px] overflow-hidden">
            <div className="settings-row px-4 py-3.5">
              <Switch label={t(lang, "autostart")} on={settings.autostart} onChange={(autostart) => void patch({ autostart })} />
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <Switch label={t(lang, "subscriptionAutoUpdate")} on={settings.subscriptionAutoUpdate !== false} onChange={(subscriptionAutoUpdate) => void patch({ subscriptionAutoUpdate })} />
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <Switch label={t(lang, "connectOnStartup")} on={settings.autoConnect} onChange={(autoConnect) => void patch({ autoConnect })} />
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <Switch label={t(lang, "autoFailover")} on={settings.autoFailover !== false} onChange={(autoFailover) => void patch({ autoFailover })} />
              <p className="mt-1.5 text-[12px] leading-[1.35] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>
                {t(lang, "autoFailoverHint")}
              </p>
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <Switch label={t(lang, "closeToTray")} on={settings.closeToTray} onChange={(closeToTray) => void patch({ closeToTray })} />
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5 core-engine-setting">
              <div className="mb-2 text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">{t(lang, "coreEngine")}</div>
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
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <Switch label={t(lang, "bypassRu")} on={settings.bypassRu} onChange={(bypassRu) => void patch({ bypassRu })} />
              <button className="text-btn mt-2" onClick={() => setTab("routing")}>{t(lang, "openRouting")}</button>
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <div className="mb-2 text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">{t(lang, "pingCheck")}</div>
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
                  <span className="mb-2 block text-[12.5px] leading-[1.35] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>{t(lang, "pingUrl")}</span>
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
            </div>
          </div>
        </section>

        <section className="mt-4">
          <div className="settings-section-title px-1 pb-2 text-[12px] font-semibold leading-[1.3] tracking-[-0.005em]" style={{ color: "var(--muted)", opacity: 0.85 }}>
            {t(lang, "overlayTitle")}
          </div>
          <div className="settings-card rounded-[18px] overflow-hidden">
            <div className="settings-row px-4 py-3.5">
              <Switch
                label={t(lang, "overlayShow")}
                on={settings.overlayEnabled}
                onChange={() => {
                  void invoke("set_overlay_visible", { visible: !settings.overlayEnabled });
                }}
              />
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <div className="mb-2 text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">{t(lang, "overlayHotkey")}</div>
              <OverlayHotkey
                value={settings.overlayHotkey || "Alt+V"}
                lang={lang}
                onSave={(overlayHotkey) => void patch({ overlayHotkey })}
              />
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <Switch
                label={t(lang, "overlayHotkeyLock")}
                on={Boolean(settings.hotkeyLocked)}
                onChange={(hotkeyLocked) => void patch({ hotkeyLocked })}
              />
              <p className="mt-1.5 text-[12px] leading-[1.35] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>
                {t(lang, "overlayHotkeyLockHint")}
              </p>
            </div>
          </div>
        </section>

        <section>
          <div className="settings-section-title px-1 pb-2 text-[12px] font-semibold leading-[1.3] tracking-[-0.005em]" style={{ color: "var(--muted)", opacity: 0.85 }}>
            {lang === "ru" ? "О программе и обновлениях" : "About & updates"}
          </div>
          <div className="settings-card rounded-[18px] overflow-hidden">
            <div className="settings-row px-4 py-3.5 update-setting">
              <div className="flex items-start justify-between gap-3">
                <div>
                  <div className="text-[14px] font-medium leading-[1.35] tracking-[-0.01em]">{t(lang, "updatesTitle")}</div>
                  <div className="mt-1 text-[12.5px] leading-[1.35] tracking-[-0.005em]" style={{ color: "var(--muted)", fontVariantNumeric: "tabular-nums" }}>
                    {t(lang, "versionLabel")} <AppVersion version={appVersion} isBeta={isBeta} />
                  </div>
                </div>
                <button
                  type="button"
                  className="text-btn glass-pill px-4 h-9 text-[13px] font-medium"
                  disabled={updateState === "checking" || installing}
                  onClick={() => void checkUpdates()}
                >
                  {updateState === "checking" ? t(lang, "checkingUpdates") : t(lang, "checkUpdates")}
                </button>
              </div>
              {updateState === "current" ? (
                <p className="mt-2 text-[12.5px]" style={{ color: "var(--good)" }}>
                  {t(lang, "updateCurrent")} (<AppVersion version={appVersion} isBeta={isBeta} />)
                </p>
              ) : null}
              {updateState === "error" ? (
                <p className="mt-2 text-[12.5px]" style={{ color: "var(--bad)" }}>{t(lang, "updateError")}</p>
              ) : null}
              {updateState === "available" && update ? (
                <div className="update-card mt-3">
                  <div className="flex items-center justify-between gap-3">
                    <span className="text-[14px] font-semibold tracking-[-0.01em]" style={{ fontVariantNumeric: "tabular-nums" }}>
                      {t(lang, "updateAvailable")}: <AppVersion version={update.version} isBeta={false} />
                    </span>
                  </div>
                  {update.body ? (
                    <>
                      <div className="mt-3 text-[12px] font-semibold tracking-[-0.005em]" style={{ color: "var(--muted)", opacity: 0.85 }}>{t(lang, "updateNotes")}</div>
                      <div className="update-notes text-[12.5px] leading-[1.45]">{update.body}</div>
                    </>
                  ) : null}
                  <button
                    type="button"
                    className="text-btn glass-pill mt-3 px-4 h-9 text-[13px] font-medium"
                    disabled={installing}
                    onClick={() => void installUpdate()}
                  >
                    {installing ? t(lang, "updateDownloading") : t(lang, "updateDownload")}
                  </button>
                  {installing ? (
                    <div className="mt-3">
                      <div className="update-progress">
                        <i style={{ width: percent !== null ? `${percent}%` : "15%" }} />
                      </div>
                      <p className="mt-2 text-[12px]" style={{ color: "var(--muted)", fontVariantNumeric: "tabular-nums" }}>
                        {finished
                          ? t(lang, "updateRestarting")
                          : `${downloadedMb}${totalMb ? ` / ${totalMb}` : ""} MB${percent !== null ? ` · ${percent}%` : ""}`}
                      </p>
                    </div>
                  ) : null}
                </div>
              ) : null}
            </div>
            <div className="settings-divider ml-4 mr-0" />
            <div className="settings-row px-4 py-3.5">
              <p className="text-[12.5px] leading-[1.35] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>
                {connection.isAdmin ? t(lang, "adminOn") : t(lang, "adminOff")}
                {connection.coreFound ? "" : ` · ${t(lang, "coreMissing")}`}
              </p>
            </div>
          </div>
        </section>
      </div>
    </div>
  );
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
      event.stopPropagation();
      event.stopImmediatePropagation();
      if (event.key === "Escape") {
        void invoke("set_hotkey_recording", { recording: false });
        setListening(false);
        return;
      }
      const next = hotkeyFromEvent(event);
      if (!next) return;
      void invoke("set_hotkey_recording", { recording: false });
      setListening(false);
      onSave(next);
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [listening, onSave]);

  return (
    <button
      type="button"
      className="search w-full text-left"
      {...(listening ? { "data-overlay-hotkey-recording": "true" } : {})}
      onClick={() => {
        void invoke("set_hotkey_recording", { recording: true });
        setListening(true);
      }}
    >
      {listening ? t(lang, "overlayListening") : value}
    </button>
  );
}
