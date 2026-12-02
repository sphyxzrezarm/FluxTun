import { AnimatePresence, motion } from "framer-motion";
import { useApp } from "../store/useApp";

export function Toasts() {
  const toasts = useApp((store) => store.toasts);
  const dismiss = useApp((store) => store.dismiss);
  return (
    <div className="toast-wrap">
      <AnimatePresence>
        {toasts.map((toast) => (
          <motion.button
            key={toast.id}
            className={toast.tone === "error" ? "toast error" : "toast"}
            onClick={() => dismiss(toast.id)}
            initial={{ opacity: 0, y: -8 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -8 }}
          >
            {toast.text}
          </motion.button>
        ))}
      </AnimatePresence>
    </div>
  );
}
