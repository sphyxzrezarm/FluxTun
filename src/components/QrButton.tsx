import { useRef, useState } from "react";
import { QrIcon } from "./Icons";
import { decodeQrFile, decodeQrScreen } from "../lib/qr";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";

export function QrButton({ className }: { className?: string } = {}) {
  const lang = useApp((store) => store.state.settings.language);
  const importText = useApp((store) => store.importText);
  const pushToast = useApp((store) => store.pushToast);
  const fileRef = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState(false);

  async function take(text: string | null) {
    setOpen(false);
    if (!text?.trim()) {
      pushToast(t(lang, "qrMiss"));
      return;
    }
    await importText(text.trim());
  }

  return (
    <div className="qr-wrap">
      <button className={className ? `qr-btn ${className} inline-flex items-center justify-center` : "qr-btn"} aria-label="QR" onClick={() => setOpen((value) => !value)}>
        <QrIcon width={18} height={18} />
      </button>
      {open ? (
        <div className="qr-pop">
          <button onClick={() => fileRef.current?.click()}>{t(lang, "qrFile")}</button>
          <button
            onClick={() => {
              setOpen(false);
              void decodeQrScreen().then(take).catch(() => pushToast(t(lang, "qrMiss")));
            }}
          >
            {t(lang, "qrScreen")}
          </button>
        </div>
      ) : null}
      <input
        ref={fileRef}
        className="sr-only"
        type="file"
        accept="image/*"
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (!file) return;
          void decodeQrFile(file).then(take).catch(() => pushToast(t(lang, "qrMiss")));
        }}
      />
    </div>
  );
}
