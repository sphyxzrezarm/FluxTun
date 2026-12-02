import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useRef, useState } from "react";
import mark from "../../docs/assets/icon.svg";
import {
  browseFolder,
  checkExisting,
  closeWindow,
  minimizeWindow,
  diskFree,
  finishSetup,
  inTauri,
  launchApp,
  revealWindow,
  runInstall,
  runUpdate,
  type ExistingInstall,
  type Phase,
} from "./api";
import { GlassSelect } from "./GlassSelect";

type Lang = "en" | "ru";
type Step = 0 | 1 | 2 | 3 | 4;

const ACCENTS = [
  { value: "violet", swatch: "#8b7cff" },
  { value: "cyan", swatch: "#38bdf8" },
  { value: "mint", swatch: "#3ee0b0" },
  { value: "rose", swatch: "#fb7185" },
  { value: "amber", swatch: "#fbbf24" },
] as const;

const copy = {
  en: {
    welcome: "Welcome to FluxTun",
    lead: "A glass desktop client for sing-box: VLESS Reality, System Proxy or TUN, and split tunneling.",
    language: "Installer language",
    start: "Start installation",
    back: "Back",
    next: "Next",
    install: "Install",
    folder: "Installation folder",
    browse: "Browse...",
    free: (drive: string, size: string) => `Free on ${drive} — ${size}`,
    freeUnknown: "Free space is unavailable for this path",
    desktop: "Create a desktop shortcut",
    startMenu: "Add to the Start menu",
    autostart: "Launch FluxTun with Windows",
    appLanguage: "Application language",
    theme: "Appearance",
    dark: "Dark",
    light: "Light",
    accent: "Accent color",
    mode: "Default connection mode",
    system: "System Proxy (no admin rights)",
    tun: "TUN (all PC and game traffic)",
    unpack: "Unpacking FluxTun, sing-box and wintun...",
    settings: "Saving settings...",
    shortcuts: "Creating shortcuts...",
    success: "FluxTun is installed",
    successLead: "The first launch will use the language, theme and mode you chose.",
    close: "Close",
    launch: "Close and launch FluxTun",
    already: "FluxTun is already installed",
    alreadyLead: "Updating keeps every subscription, server and setting.",
    update: "Update",
    updated: "Update complete",
    updatedLead: "Your subscriptions, servers and settings were left in place.",
    updating: "Updating FluxTun...",
    failed: "Installation failed",
    english: "English",
    russian: "Русский",
  },
  ru: {
    welcome: "Добро пожаловать в FluxTun",
    lead: "Стеклянный клиент для sing-box: VLESS Reality, System Proxy или TUN и раздельное туннелирование.",
    language: "Язык установщика",
    start: "Начать установку",
    back: "Назад",
    next: "Далее",
    install: "Установить",
    folder: "Папка установки",
    browse: "Обзор...",
    free: (drive: string, size: string) => `Свободно на ${drive} — ${size}`,
    freeUnknown: "Не удалось определить свободное место",
    desktop: "Создать ярлык на Рабочем столе",
    startMenu: "Добавить в меню «Пуск»",
    autostart: "Запускать FluxTun вместе с Windows",
    appLanguage: "Язык приложения",
    theme: "Тема оформления",
    dark: "Тёмная (Dark)",
    light: "Светлая (Light)",
    accent: "Акцентный цвет",
    mode: "Режим подключения по умолчанию",
    system: "System Proxy (без прав админа)",
    tun: "TUN (весь трафик ПК и игр)",
    unpack: "Распаковка FluxTun, sing-box и wintun...",
    settings: "Сохранение настроек...",
    shortcuts: "Создание ярлыков...",
    success: "FluxTun установлен",
    successLead: "При первом запуске применятся выбранные язык, тема и режим.",
    close: "Закрыть",
    launch: "Закрыть и запустить FluxTun",
    already: "FluxTun уже установлен",
    alreadyLead: "При обновлении все подписки, серверы и настройки сохранятся.",
    update: "Обновить",
    updated: "Обновление завершено",
    updatedLead: "Подписки, серверы и настройки остались на месте.",
    updating: "Обновление FluxTun...",
    failed: "Установка не завершилась",
    english: "English",
    russian: "Русский",
  },
} as const;

function formatBytes(bytes: number) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  const digits = index === 0 ? 0 : 1;
  return `${value.toFixed(digits)} ${units[index]}`;
}

export function App() {
  const [ready, setReady] = useState(false);
  const [step, setStep] = useState<Step>(1);
  const [existing, setExisting] = useState<ExistingInstall | null>(null);
  const [updating, setUpdating] = useState(false);
  const [lang, setLang] = useState<Lang>("en");
  const [appLang, setAppLang] = useState<Lang>("en");
  const [appLangTouched, setAppLangTouched] = useState(false);
  const [theme, setTheme] = useState("dark");
  const [accent, setAccent] = useState("violet");
  const [mode, setMode] = useState("system");
  const [path, setPath] = useState("C:\\Program Files\\FluxTun");
  const [desktop, setDesktop] = useState(true);
  const [startMenu, setStartMenu] = useState(true);
  const [autostart, setAutostart] = useState(false);
  const [free, setFree] = useState<{ drive: string; freeBytes: number } | null>(null);
  const [phase, setPhase] = useState<Phase | "idle">("idle");
  const [error, setError] = useState("");
  const started = useRef(false);
  const text = copy[lang];
  const accentColor = ACCENTS.find((item) => item.value === accent)?.swatch ?? "#8b7cff";

  useEffect(() => {
    if (!inTauri) document.body.classList.add("browser-preview");
    let alive = true;
    void (async () => {
      await revealWindow();
      const found = await checkExisting();
      if (!alive) return;
      if (found) {
        setExisting(found);
        setStep(0);
      }
      setReady(true);
    })();
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    if (!appLangTouched) setAppLang(lang);
  }, [lang, appLangTouched]);

  useEffect(() => {
    let alive = true;
    void diskFree(path).then((value) => {
      if (alive) setFree(value);
    });
    return () => {
      alive = false;
    };
  }, [path]);

  useEffect(() => {
    if (step !== 4 || started.current) return;
    started.current = true;
    const report = (next: Phase, message?: string) => {
      setPhase(next);
      if (message) setError(message);
    };
    const task = updating && existing
      ? runUpdate(existing.installPath, report)
      : runInstall(
          { path, desktop, startMenu, autostart, language: appLang, theme, accent, mode },
          report,
        );
    void task.catch((reason: unknown) => {
      setPhase("error");
      setError(reason instanceof Error ? reason.message : String(reason));
    });
  }, [accent, appLang, autostart, desktop, existing, mode, path, startMenu, step, theme, updating]);

  const progress = phase === "unpack" ? 34 : phase === "settings" ? 68 : phase === "shortcuts" || phase === "done" ? 100 : 8;
  const busy = step === 4 && phase !== "done" && phase !== "error";

  return (
    <motion.div
      className="shell bg-[#0B0D12]/94"
      style={{ ["--accent" as string]: accentColor }}
      initial={{ opacity: 0, scale: 0.96, y: 10 }}
      animate={ready ? { opacity: 1, scale: 1, y: 0 } : { opacity: 0, scale: 0.96, y: 10 }}
      transition={{ type: "spring", stiffness: 280, damping: 26 }}
    >
      <div className="glow glow-a pointer-events-none" />
      <div className="glow glow-b pointer-events-none" />
      <header className="header h-10 w-full shrink-0 flex items-center justify-between px-4">
        <div className="header-drag" data-tauri-drag-region />
        <div className="brand flex items-center gap-2.5">
          <img src={mark} alt="" />
          <span>FluxTun</span>
        </div>
        <div className="steps" aria-label="1 • 2 • 3 • 4" style={step === 0 ? { visibility: "hidden" } : undefined}>
          {[1, 2, 3, 4].map((number, index) => (
            <span key={number} className="contents">
              <span className={number === step ? "step-num active font-bold scale-110" : "step-num"}>{number}</span>
              {index < 3 && <span className="step-dot text-white/25">•</span>}
            </span>
          ))}
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-1.5">
          <button type="button" className="win-icon w-8 h-8 rounded-lg inline-flex items-center justify-center p-0 leading-none select-none" aria-label="Minimize" onClick={() => void minimizeWindow()}>
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="M3.5 8h9" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
            </svg>
          </button>
          <button type="button" className="win-icon close w-8 h-8 rounded-lg inline-flex items-center justify-center p-0 leading-none select-none" aria-label={text.close} onClick={() => void closeWindow()}>
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="M4 4 12 12 M12 4 4 12" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
            </svg>
          </button>
        </div>
      </header>

      <main className="stage relative pointer-events-auto overflow-visible">
        <AnimatePresence mode="wait">
          {step === 0 && existing && (
            <motion.section key="installed" className="welcome relative z-30" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -8 }}>
              <img src={mark} alt="" />
              <div>
                <h1>{text.already}</h1>
                <p className="lead">{text.alreadyLead}</p>
                <p className="lead">{existing.installPath}{existing.installedVersion ? ` · ${existing.installedVersion}` : ""}</p>
              </div>
            </motion.section>
          )}

          {step === 1 && (
            <motion.section key="welcome" className="welcome relative z-30" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -8 }}>
              <img src={mark} alt="" />
              <div>
                <h1>{text.welcome}</h1>
                <p className="lead">{text.lead}</p>
              </div>
              <label className="field lang-row relative z-30">
                <span>{text.language}</span>
                <GlassSelect
                  ariaLabel={text.language}
                  value={lang}
                  onChange={(value) => setLang(value as Lang)}
                  options={[
                    { value: "en", label: text.english },
                    { value: "ru", label: text.russian },
                  ]}
                />
              </label>
            </motion.section>
          )}

          {step === 2 && (
            <motion.section key="path" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -8 }}>
              <label className="field">
                <span>{text.folder}</span>
                <div className="path-row">
                  <input value={path} onChange={(event) => setPath(event.target.value)} spellCheck={false} />
                  <button
                    type="button"
                    className="btn"
                    onClick={() => {
                      void browseFolder(path).then((next) => {
                        if (next) setPath(next);
                      });
                    }}
                  >
                    {text.browse}
                  </button>
                </div>
              </label>
              <p className="space">{free ? text.free(free.drive, formatBytes(free.freeBytes)) : text.freeUnknown}</p>
              <div className="checks">
                <Check label={text.desktop} checked={desktop} onChange={setDesktop} />
                <Check label={text.startMenu} checked={startMenu} onChange={setStartMenu} />
                <Check label={text.autostart} checked={autostart} onChange={setAutostart} />
              </div>
            </motion.section>
          )}

          {step === 3 && (
            <motion.section key="config" className="grid-2 overflow-visible" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -8 }}>
              <label className="field">
                <span>{text.appLanguage}</span>
                <GlassSelect
                  ariaLabel={text.appLanguage}
                  value={appLang}
                  onChange={(value) => {
                    setAppLangTouched(true);
                    setAppLang(value as Lang);
                  }}
                  options={[
                    { value: "en", label: text.english },
                    { value: "ru", label: text.russian },
                  ]}
                />
              </label>
              <label className="field">
                <span>{text.theme}</span>
                <GlassSelect
                  ariaLabel={text.theme}
                  value={theme}
                  onChange={setTheme}
                  options={[
                    { value: "dark", label: text.dark },
                    { value: "light", label: text.light },
                  ]}
                />
              </label>
              <div className="field">
                <span>{text.accent}</span>
                <div className="flex items-center gap-2" role="radiogroup" aria-label={text.accent}>
                  {ACCENTS.map((item) => {
                    const name = item.value[0].toUpperCase() + item.value.slice(1);
                    const selected = accent === item.value;
                    return (
                      <button
                        key={item.value}
                        type="button"
                        role="radio"
                        aria-checked={selected}
                        aria-label={name}
                        title={name}
                        className={selected ? "accent-dot is-on w-7 h-7 rounded-full shrink-0" : "accent-dot w-7 h-7 rounded-full shrink-0"}
                        style={{ background: item.swatch }}
                        onClick={() => setAccent(item.value)}
                      >
                        {selected && (
                          <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
                            <path d="M3.5 8.2 6.4 11.1 12.5 4.8" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
                          </svg>
                        )}
                      </button>
                    );
                  })}
                </div>
              </div>
              <label className="field overflow-visible">
                <span>{text.mode}</span>
                <GlassSelect
                  ariaLabel={text.mode}
                  value={mode}
                  onChange={setMode}
                  options={[
                    { value: "system", label: text.system },
                    { value: "tun", label: text.tun },
                  ]}
                />
              </label>
            </motion.section>
          )}

          {step === 4 && (
            <motion.section key="install" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -8 }}>
              <AnimatePresence mode="wait">
                {phase !== "done" && phase !== "error" ? (
                  <motion.div key="bar" className="progress-block" exit={{ opacity: 0, y: -6 }}>
                    <p className="phase">{updating ? text.updating : phase === "settings" ? text.settings : phase === "shortcuts" ? text.shortcuts : text.unpack}</p>
                    <div className="track" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={progress}>
                      <motion.div className="bar" animate={{ width: `${progress}%` }} transition={{ type: "spring", stiffness: 120, damping: 20 }} />
                    </div>
                  </motion.div>
                ) : phase === "error" ? (
                  <motion.div key="error" className="done-block" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }}>
                    <h2 className="done-title">{text.failed}</h2>
                    <p className="error">{error}</p>
                  </motion.div>
                ) : (
                  <motion.div key="done" className="done-block" initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }}>
                    <h2 className="done-title">{updating ? text.updated : text.success}</h2>
                    <p className="lead">{updating ? text.updatedLead : text.successLead}</p>
                  </motion.div>
                )}
              </AnimatePresence>
            </motion.section>
          )}
        </AnimatePresence>
      </main>

      <footer className="footer relative z-10 pointer-events-auto shrink-0">
        {step > 1 && step < 4 ? (
          <button type="button" className="btn ghost" disabled={busy} onClick={() => setStep((value) => (value - 1) as Step)}>
            {text.back}
          </button>
        ) : (
          <span />
        )}
        <div className="flex gap-2">
          {step === 0 && (
            <>
              <button type="button" className="btn" onClick={() => void finishSetup()}>{text.close}</button>
              <button
                type="button"
                className="btn primary inline-flex items-center justify-center gap-2 whitespace-nowrap"
                onClick={() => {
                  setUpdating(true);
                  setPhase("idle");
                  setError("");
                  setStep(4);
                }}
              >
                <svg viewBox="0 0 24 24" width="16" height="16" className="shrink-0" aria-hidden="true">
                  <path d="M21 12a9 9 0 0 1-15.5 6.2M3 12A9 9 0 0 1 18.5 5.8" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
                  <path d="M18 2.5v4h-4M6 21.5v-4h4" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
                </svg>
                {text.update}
              </button>
            </>
          )}
          {step === 1 && (
            <button type="button" className="btn primary" onClick={() => setStep(2)}>
              {text.start}
            </button>
          )}
          {step === 2 && (
            <button type="button" className="btn primary" disabled={!path.trim()} onClick={() => setStep(3)}>
              {text.next}
            </button>
          )}
          {step === 3 && (
            <button type="button" className="btn primary" onClick={() => setStep(4)}>
              {text.install}
            </button>
          )}
          {step === 4 && (phase === "done" || phase === "error") && (
            <>
              <button type="button" className="btn" onClick={() => void finishSetup()}>
                {text.close}
              </button>
              {phase === "done" && (
                <button
                  type="button"
                  className="btn primary"
                  onClick={() => {
                    void launchApp().then(() => finishSetup());
                  }}
                >
                  {text.launch}
                </button>
              )}
            </>
          )}
        </div>
      </footer>
    </motion.div>
  );
}

function Check({ label, checked, onChange }: { label: string; checked: boolean; onChange: (value: boolean) => void }) {
  return (
    <button type="button" className={checked ? "check on" : "check"} aria-pressed={checked} onClick={() => onChange(!checked)}>
      <span className="box" aria-hidden="true">
        {checked && (
          <svg viewBox="0 0 16 16" width="12" height="12">
            <path d="M3.5 8.2 6.4 11.1 12.5 4.8" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
          </svg>
        )}
      </span>
      <span>{label}</span>
    </button>
  );
}
