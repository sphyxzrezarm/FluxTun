import { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import QRCode from "qrcode";
import { displayName } from "../lib/format";
import { t } from "../lib/i18n";
import { useApp } from "../store/useApp";
import type { ServerView } from "../types";

interface MenuState {
  server: ServerView;
  x: number;
  y: number;
}

export function useServerMenu() {
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [qr, setQr] = useState<{ title: string; png: string } | null>(null);
  const open = (server: ServerView, x: number, y: number) => setMenu({ server, x, y });
  const layer = (
    <>
      {menu ? (
        <ServerMenu
          menu={menu}
          onClose={() => setMenu(null)}
          onQr={(png, title) => {
            setMenu(null);
            setQr({ png, title });
          }}
        />
      ) : null}
      {qr ? <QrDialog title={qr.title} png={qr.png} onClose={() => setQr(null)} /> : null}
    </>
  );
  return { open, layer };
}

function ServerMenu({
  menu,
  onClose,
  onQr,
}: {
  menu: MenuState;
  onClose: () => void;
  onQr: (png: string, title: string) => void;
}) {
  const lang = useApp((store) => store.state.settings.language);
  const pingOne = useApp((store) => store.pingOne);
  const removeServer = useApp((store) => store.removeServer);
  const pushToast = useApp((store) => store.pushToast);
  const left = Math.max(8, Math.min(menu.x, window.innerWidth - 220));
  const top = Math.max(8, Math.min(menu.y, window.innerHeight - 188));

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    const onPointer = () => onClose();
    window.addEventListener("keydown", onKey);
    window.addEventListener("mousedown", onPointer);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("mousedown", onPointer);
    };
  }, [onClose]);

  async function copy() {
    if (!menu.server.raw) return;
    await navigator.clipboard.writeText(menu.server.raw);
    pushToast(t(lang, "copied"));
    onClose();
  }

  async function show() {
    if (!menu.server.raw) return;
    const png = await QRCode.toDataURL(menu.server.raw, { margin: 1, width: 280, color: { dark: "#141824", light: "#ffffff" } });
    onQr(png, displayName(menu.server.name));
  }

  return createPortal(
    <div className="ctx glass" style={{ left, top }} onMouseDown={(event) => event.stopPropagation()}>
      <button onClick={() => { void pingOne(menu.server.id); onClose(); }}>{t(lang, "ping")}</button>
      <button onClick={() => void copy()} disabled={!menu.server.raw}>{t(lang, "copyLink")}</button>
      <button onClick={() => void show()} disabled={!menu.server.raw}>{t(lang, "showQr")}</button>
      {menu.server.subscriptionId ? null : (
        <button className="danger" onClick={() => { void removeServer(menu.server.id); onClose(); }}>{t(lang, "delete")}</button>
      )}
    </div>,
    document.body,
  );
}

function QrDialog({ title, png, onClose }: { title: string; png: string; onClose: () => void }) {
  const lang = useApp((store) => store.state.settings.language);
  return createPortal(
    <div className="dialog-backdrop" onClick={onClose}>
      <div className="dialog qr-dialog" onClick={(event) => event.stopPropagation()}>
        <h2 className="text-base font-semibold">{title}</h2>
        <img src={png} alt="QR" width={220} height={220} />
        <button className="secondary" onClick={onClose}>{t(lang, "cancel")}</button>
      </div>
    </div>,
    document.body,
  );
}
