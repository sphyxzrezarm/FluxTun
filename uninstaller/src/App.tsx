import { AnimatePresence, motion } from "framer-motion";
import { useEffect, useState } from "react";
import mark from "../../docs/assets/icon.svg";
import {
  cancelUninstall,
  closeUninstall,
  minimizeWindow,
  inTauri,
  loadLocale,
  revealWindow,
  runUninstall,
  type Lang,
  type Phase,
} from "./api";

const copy = {
  en: {
    title: "Uninstall FluxTun",
    question: "Are you sure you want to remove FluxTun from this computer?",
    keep: "Keep subscriptions and settings",
    keepHint: "Leaves %APPDATA%\\FluxTun, so links, subscriptions and routing rules survive a later reinstall.",
    wipe: "Remove everything",
    wipeHint: "Deletes the program folder and %APPDATA%\\FluxTun, including subscriptions, servers and configs.",
    cancel: "Cancel",
    uninstall: "Uninstall",
    close: "Close",
    success: "FluxTun has been removed",
    stop: "Stopping FluxTun and sing-box...",
    proxy: "Resetting the system proxy...",
    shortcuts: "Removing shortcuts and registry entries...",
    folder: "Removing the program folder...",
    data: "Removing subscriptions and settings...",
    failed: "Uninstall did not finish",
  },
  ru: {
    title: "Удаление FluxTun",
    question: "Вы уверены, что хотите удалить FluxTun с этого компьютера?",
    keep: "Оставить подписки и настройки",
    keepHint: "Папка %APPDATA%\\FluxTun сохранится: ссылки, подписки и правила маршрутизации останутся для следующей установки.",
    wipe: "Удалить всё полностью",
    wipeHint: "Стирает папку программы и %APPDATA%\\FluxTun со всеми подписками, серверами и конфигами.",
    cancel: "Отмена",
    uninstall: "Удалить",
    close: "Закрыть",
    success: "FluxTun успешно удалён",
    stop: "Остановка FluxTun и sing-box...",
    proxy: "Сброс системного прокси...",
    shortcuts: "Удаление ярлыков и записей реестра...",
    folder: "Удаление папки программы...",
    data: "Удаление подписок и настроек...",
    failed: "Удаление не завершилось",
  },
} as const;

type Stage = "ask" | "work" | "done" | "error";

export function App() {
  const [ready, setReady] = useState(false);
  const [lang, setLang] = useState<Lang>("en");
  const [choice, setChoice] = useState<"keep" | "wipe">("keep");
  const [stage, setStage] = useState<Stage>("ask");
  const [phase, setPhase] = useState<Phase>("stop");
  const [error, setError] = useState("");
  const text = copy[lang];
  const steps: Phase[] = choice === "wipe" ? ["stop", "proxy", "shortcuts", "folder", "data"] : ["stop", "proxy", "shortcuts", "folder"];
  const stepIndex = Math.max(steps.indexOf(phase), 0);
  const progress = phase === "done" ? 100 : Math.round(((stepIndex + 1) / steps.length) * 100);

  useEffect(() => {
    if (!inTauri) document.body.classList.add("browser-preview");
    let alive = true;
    void (async () => {
      const next = await loadLocale();
      if (!alive) return;
      setLang(next);
      await revealWindow();
      if (alive) setReady(true);
    })();
    return () => {
      alive = false;
    };
  }, []);

  const dismiss = () => {
    if (stage === "done" || stage === "error") void closeUninstall();
    else void cancelUninstall();
  };

  return (
    <motion.div
      className="shell bg-[#0B0D12]/94"
      initial={{ opacity: 0, scale: 0.96, y: 8 }}
      animate={ready ? { opacity: 1, scale: 1, y: 0 } : { opacity: 0, scale: 0.96, y: 8 }}
      transition={{ type: "spring", stiffness: 280, damping: 26 }}
    >
      <div className="glow" />
      <header className="header h-10 w-full shrink-0 flex items-center justify-between px-4">
        <div className="header-drag" data-tauri-drag-region />
        <div className="brand flex items-center gap-2.5">
          <img src={mark} alt="" />
          <span>FluxTun</span>
        </div>
        <div className="ml-auto flex shrink-0 items-center gap-1.5">
          <button type="button" className="win-icon w-8 h-8 rounded-lg inline-flex items-center justify-center p-0 leading-none select-none" aria-label="Minimize" onClick={() => void minimizeWindow()}>
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="M3.5 8h9" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
            </svg>
          </button>
          <button type="button" className="win-icon close w-8 h-8 rounded-lg inline-flex items-center justify-center p-0 leading-none select-none" aria-label={text.close} disabled={stage === "work"} onClick={dismiss}>
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="M4 4 12 12 M12 4 4 12" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
            </svg>
          </button>
        </div>
      </header>
      <main className="stage">
        <AnimatePresence mode="wait">
          {stage === "ask" && (
            <motion.section key="ask" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -6 }}>
              <h1 className="brand-row">{text.title}</h1>
              <p className="lead">{text.question}</p>
              <div className="choices" role="radiogroup" aria-label={text.title}>
                <Choice on={choice === "keep"} title={text.keep} hint={text.keepHint} onClick={() => setChoice("keep")} />
                <Choice on={choice === "wipe"} title={text.wipe} hint={text.wipeHint} onClick={() => setChoice("wipe")} />
              </div>
            </motion.section>
          )}
          {stage === "work" && (
            <motion.section key="work" className="progress" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
              <p className="phase">{text[phase === "done" ? "folder" : phase]}</p>
              <div className="track" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={progress}>
                <motion.div className="bar" animate={{ width: `${progress}%` }} transition={{ type: "spring", stiffness: 120, damping: 20 }} />
              </div>
            </motion.section>
          )}
          {stage === "done" && (
            <motion.section key="done" className="done" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }}>
              <h1 className="brand-row">{text.success}</h1>
            </motion.section>
          )}
          {stage === "error" && (
            <motion.section key="error" className="done" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }}>
              <h1>{text.failed}</h1>
              <p className="error">{error}</p>
            </motion.section>
          )}
        </AnimatePresence>
      </main>
      <footer className="footer">
        {stage === "ask" ? (
          <>
            <button type="button" className="btn" onClick={() => void cancelUninstall()}>
              {text.cancel}
            </button>
            <button
              type="button"
              className="btn danger border border-rose-500/40 bg-rose-500/15 text-rose-200 hover:border-rose-400/60 hover:bg-rose-500/25"
              onClick={() => {
                setStage("work");
                void runUninstall(choice === "wipe", setPhase)
                  .then(() => setStage("done"))
                  .catch((reason: unknown) => {
                    setError(reason instanceof Error ? reason.message : String(reason));
                    setStage("error");
                  });
              }}
            >
              {text.uninstall}
            </button>
          </>
        ) : stage === "done" || stage === "error" ? (
          <>
            <span />
            <button type="button" className="btn" onClick={() => void closeUninstall()}>
              {text.close}
            </button>
          </>
        ) : (
          <span />
        )}
      </footer>
    </motion.div>
  );
}

function Choice({ on, title, hint, onClick }: { on: boolean; title: string; hint: string; onClick: () => void }) {
  return (
    <button type="button" role="radio" aria-checked={on} className={on ? "choice on" : "choice"} onClick={onClick}>
      <span className="dot" aria-hidden="true">
        {on ? (
          <svg viewBox="0 0 16 16" width="10" height="10">
            <path d="M3.5 8.2 6.4 11.1 12.5 4.8" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        ) : null}
      </span>
      <span>
        <strong>{title}</strong>
        <span>{hint}</span>
      </span>
    </button>
  );
}
