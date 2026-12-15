import { useEffect, useState } from "react";
import { Mouse, Keyboard, Globe2, X, RotateCcw } from "lucide-react";
import { t } from "./language";

export type Command = "back" | "forward" | "up" | "address" | "find" | "off";
export type Bindings = Record<string, Command>;
const defaults: Bindings = { mouse3: "back", mouse4: "forward", mouse1: "off" };
export function readBindings(): Bindings {
  try {
    return {
      ...defaults,
      ...JSON.parse(localStorage.getItem("bindings") || "{}"),
    };
  } catch {
    return defaults;
  }
}
export function keyCode(e: KeyboardEvent) {
  return [
    e.ctrlKey ? "Ctrl" : "",
    e.altKey ? "Alt" : "",
    e.shiftKey ? "Shift" : "",
    e.code || e.key,
  ]
    .filter(Boolean)
    .join("+");
}
export function Preferences({
  bindings,
  update,
  lang,
  language,
  close,
}: {
  bindings: Bindings;
  update: (v: Bindings) => void;
  lang: string;
  language: (v: string) => void;
  close: () => void;
}) {
  const [listen, capture] = useState(false);
  const options: Record<Command, string> = {
    back: t("Mundur"),
    forward: t("Maju"),
    up: t("Folder induk"),
    address: t("Edit alamat"),
    find: t("Cari"),
    off: t("Nonaktif"),
  };
  const label = (id: string) =>
    id.startsWith("mouse") ? "Mouse " + (Number(id.slice(5)) + 1) : id;
  useEffect(() => {
    function record(id: string) {
      if (!(id in bindings)) update({ ...bindings, [id]: "up" });
      capture(false);
    }
    function key(e: KeyboardEvent) {
      if (e.key === "Escape") {
        listen ? capture(false) : close();
        e.preventDefault();
        return;
      }
      if (!listen) return;
      e.preventDefault();
      if (
        !e.repeat &&
        (/^F(1[3-9]|2[0-4])$/.test(e.key) ||
          (e.ctrlKey && e.shiftKey && /^Key[A-Z]$/.test(e.code)))
      )
        record(keyCode(e));
    }
    function mouse(e: MouseEvent) {
      if (e.button === 0 || e.button === 2) return;
      e.preventDefault();
      if (listen && e.type === "mousedown") record("mouse" + e.button);
    }
    window.addEventListener("keydown", key, true);
    window.addEventListener("mousedown", mouse, true);
    window.addEventListener("mouseup", mouse, true);
    return () => {
      window.removeEventListener("keydown", key, true);
      window.removeEventListener("mousedown", mouse, true);
      window.removeEventListener("mouseup", mouse, true);
    };
  });
  return (
    <div
      className="cover dim"
      onMouseDown={(e) => {
        if (e.button === 0 && e.target === e.currentTarget) close();
      }}
    >
      <div
        className="card prefs"
        role="dialog"
        aria-modal="true"
        aria-label={t("Pengaturan")}
      >
        <header>
          <h2>{t("Pengaturan")}</h2>
          <button aria-label={t("Tutup")} onClick={close}>
            <X />
          </button>
        </header>
        <label>
          <Globe2 size={18} />
          Bahasa / Language
          <select value={lang} onChange={(e) => language(e.target.value)}>
            <option value="id">Bahasa Indonesia</option>
            <option value="en">English</option>
          </select>
        </label>
        <hr />
        <h3>
          <Mouse size={18} />
          {t("Tombol mouse")}
        </h3>
        {Object.entries(bindings).map(([key, value]) => (
          <label key={key}>
            {label(key)}
            <select
              aria-label={label(key)}
              value={value}
              onChange={(e) =>
                update({ ...bindings, [key]: e.target.value as Command })
              }
            >
              {Object.entries(options).map(([id, text]) => (
                <option key={id} value={id}>
                  {text}
                </option>
              ))}
            </select>
            {!(key in defaults) && (
              <button
                onClick={() => {
                  const copy = { ...bindings };
                  delete copy[key];
                  update(copy);
                }}
              >
                <X />
              </button>
            )}
          </label>
        ))}
        <small>
          {t(
            "Untuk tombol tambahan yang tidak terdeteksi, petakan lewat software mouse ke F13–F24 atau Ctrl+Shift+huruf.",
          )}
        </small>
        <div className="flex gap-2">
          <button className="outline" onClick={() => capture(!listen)}>
            {listen ? t("Tekan tombol sekarang…") : t("Tambah tombol")}
          </button>
          <button
            onClick={() => {
              capture(false);
              update({ ...defaults });
            }}
          >
            <RotateCcw />
            {t("Reset")}
          </button>
        </div>
        <hr />
        <h3>
          <Keyboard size={18} />
          {t("Pintasan keyboard")}
        </h3>
        {[
          [options.back, "Backspace / Alt+←"],
          [options.forward, "Alt+→"],
          [options.up, "Alt+↑"],
          [options.address, "Ctrl+L / Alt+D / F4"],
          [options.find, "Ctrl+F / F3"],
          [t("Buka pilihan"), "Enter"],
          [t("Salin lokasi"), "Ctrl+C"],
          [t("Segarkan / pindai ulang"), "F5"],
        ].map(([action, keys]) => (
          <div className="keyrow" key={keys}>
            {action}
            <kbd>{keys}</kbd>
          </div>
        ))}
      </div>
    </div>
  );
}
