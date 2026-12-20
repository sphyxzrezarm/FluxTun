import { useEffect } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function ConfirmDeleteModal({
  name,
  onCancel,
  onConfirm,
}: {
  name: string | null;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  const lang = useApp((store) => store.state.settings.language);
  const open = Boolean(name);

  useEffect(() => {
    if (!open) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      onCancel();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onCancel]);

  return (
    <AnimatePresence>
      {open ? (
        <motion.div
          className="dialog-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.18 }}
          onClick={onCancel}
        >
          <motion.div
            className="dialog glass-dialog"
            role="dialog"
            aria-modal="true"
            aria-labelledby="delete-sub-title"
            initial={{ y: 16, scale: 0.98, opacity: 0 }}
            animate={{ y: 0, scale: 1, opacity: 1 }}
            exit={{ y: 12, scale: 0.98, opacity: 0 }}
            transition={{ duration: 0.2 }}
            onClick={(event) => event.stopPropagation()}
          >
            <h2 id="delete-sub-title" className="text-[17px] font-semibold leading-[1.3] tracking-[-0.015em]">
              {t(lang, "deleteSubscriptionTitle")}
            </h2>
            <p className="mt-2 text-[13px] font-medium leading-[1.4] tracking-[-0.01em]">{name}</p>
            <p className="mt-1.5 text-[12.5px] leading-[1.45] tracking-[-0.005em]" style={{ color: "var(--muted)" }}>
              {t(lang, "deleteSubscriptionBody")}
            </p>
            <div className="mt-4 flex gap-2">
              <button type="button" className="glass-pill flex-1 h-11 px-4 text-[14px] font-semibold" onClick={onCancel}>
                {t(lang, "cancel")}
              </button>
              <button type="button" className="danger-fill flex-1 h-11 px-4 text-[14px] font-semibold" onClick={onConfirm}>
                {t(lang, "delete")}
              </button>
            </div>
          </motion.div>
        </motion.div>
      ) : null}
    </AnimatePresence>
  );
}
