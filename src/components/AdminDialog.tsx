import { AnimatePresence, motion } from "framer-motion";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function AdminDialog() {
  const open = useApp((store) => store.adminOpen);
  const setAdmin = useApp((store) => store.setAdmin);
  const relaunch = useApp((store) => store.relaunch);
  const lang = useApp((store) => store.state.settings.language);
  return (
    <AnimatePresence>
      {open ? (
        <motion.div className="dialog-backdrop" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }}>
          <motion.div className="dialog" initial={{ y: 16, scale: 0.98 }} animate={{ y: 0, scale: 1 }} exit={{ y: 12, opacity: 0 }}>
            <h2 className="text-[17px] font-semibold leading-[1.3] tracking-[-0.015em]" style={{ fontFamily: '"SF Pro Display", "SF Pro", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif' }}>{t(lang, "needAdmin")}</h2>
            <p className="mt-2 text-[12.5px] leading-[1.45] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>{t(lang, "needAdminBody")}</p>
            <div className="mt-4 flex flex-col gap-2">
              <button className="primary" onClick={() => void relaunch()}>{t(lang, "relaunch")}</button>
              <button className="secondary" onClick={() => setAdmin(false)}>{t(lang, "cancel")}</button>
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
