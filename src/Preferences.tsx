import { useEffect, useState } from "react";
import { Mouse, Keyboard, Globe2, X, RotateCcw } from "lucide-react";
import { t } from "./language";

export const commands = [
  "back",
  "forward",
  "up",
  "address",
  "find",
  "open",
  "copy",
  "selectAll",
  "refresh",
  "view",
  "previous",
  "next",
  "left",
  "right",
  "trash",
  "permanent",
] as const;
export type Command = (typeof commands)[number] | "off";
export type Bindings = Record<string, Command>;
const mouseDefaults: Bindings = {
  mouse3: "back",
  mouse4: "forward",
  mouse1: "off",
};
const keyboardDefaults: Bindings = {
  Backspace: "back",
  "Alt+ArrowLeft": "back",
  "Alt+ArrowRight": "forward",
  "Alt+ArrowUp": "up",
  "Ctrl+KeyL": "address",
  "Alt+KeyD": "address",
  F4: "address",
  "Ctrl+KeyF": "find",
  F3: "find",
  Enter: "open",
  "Ctrl+KeyC": "copy",
  "Ctrl+KeyA": "selectAll",
  F5: "refresh",
  "Ctrl+KeyG": "view",
  ArrowUp: "previous",
  ArrowDown: "next",
  ArrowLeft: "left",
  ArrowRight: "right",
  Delete: "trash",
  "Shift+Delete": "permanent",
};
const defaults = { ...mouseDefaults, ...keyboardDefaults };
export function readBindings(): Bindings {
  try {
    const saved = JSON.parse(localStorage.getItem("bindings") || "{}");
    const valid = Object.entries(saved).filter(
      ([, v]) =>
        v === "off" || commands.includes(v as (typeof commands)[number]),
    );
    return { ...defaults, ...Object.fromEntries(valid) } as Bindings;
  } catch {
    return { ...defaults };
  }
}
export function keyCode(e: KeyboardEvent) {
  const code =
    e.code ||
    (/^[a-z]$/i.test(e.key)
      ? "Key" + e.key.toUpperCase()
      : /^[0-9]$/.test(e.key)
        ? "Digit" + e.key
        : e.key);
  return [
    e.ctrlKey ? "Ctrl" : "",
    e.altKey ? "Alt" : "",
    e.shiftKey ? "Shift" : "",
    code,
  ]
    .filter(Boolean)
    .join("+");
}
export const keyLabel = (code: string) =>
  code
    .replace(/Key(?=[A-Z])|Digit(?=[0-9])/g, "")
    .replace("ArrowLeft", "←")
    .replace("ArrowRight", "→")
    .replace("ArrowUp", "↑")
    .replace("ArrowDown", "↓");
export function shortcut(bindings: Bindings, action: Command) {
  return Object.keys(bindings)
    .filter((k) => !k.startsWith("mouse") && bindings[k] === action)
    .map(keyLabel)
    .join(" / ");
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
  const [listen, capture] = useState<{
    action: Command | "mouse";
    replace?: string;
  } | null>(null);
  const [warning, warn] = useState("");
  const options: Record<Command, string> = {
    back: t("Mundur"),
    forward: t("Maju"),
    up: t("Folder induk"),
    address: t("Edit alamat"),
    find: t("Cari"),
    off: t("Nonaktif"),
    view: t("Ganti tampilan"),
    open: t("Buka pilihan"),
    copy: t("Salin lokasi"),
    selectAll: t("Pilih semua di halaman"),
    refresh: t("Segarkan / pindai ulang"),
    previous: t("Baris sebelumnya"),
    next: t("Baris berikutnya"),
    left: t("Kartu kiri"),
    right: t("Kartu kanan"),
    trash: "Recycle Bin",
    permanent: t("Hapus permanen"),
  };
  function start(action: Command | "mouse", replace?: string) {
    capture({ action, replace });
    warn("");
  }
  function cancel() {
    capture(null);
    warn("");
  }
  function clearKey(copy: Bindings, key: string) {
    if (key in keyboardDefaults) copy[key] = "off";
    else delete copy[key];
  }
  function reset(mouse: boolean) {
    const other = Object.entries(bindings).filter(
      ([key]) => key.startsWith("mouse") !== mouse,
    );
    update({
      ...Object.fromEntries(other),
      ...(mouse ? mouseDefaults : keyboardDefaults),
    });
    cancel();
  }
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.key === "Escape") {
        listen ? cancel() : close();
        e.preventDefault();
        return;
      }
      if (!listen) {
        if (e.key === "F5") e.preventDefault();
        return;
      }
      e.preventDefault();
      if (
        e.repeat ||
        ["Control", "Alt", "Shift", "Meta", "AltGraph"].includes(e.key)
      )
        return;
      const id = keyCode(e);
      if (
        e.metaKey ||
        (e.key === "F4" && e.altKey) ||
        e.key === "Tab" ||
        !id ||
        id === "Unidentified"
      ) {
        warn(t("Tombol ini dicadangkan."));
        return;
      }
      if (bindings[id] && bindings[id] !== "off" && listen.replace !== id) {
        warn(t("Sudah digunakan untuk ") + options[bindings[id]]);
        return;
      }
      const copy = { ...bindings };
      if (listen.replace) clearKey(copy, listen.replace);
      copy[id] = listen.action === "mouse" ? "up" : listen.action;
      update(copy);
      cancel();
    }
    function mouse(e: MouseEvent) {
      if (e.button === 0 || e.button === 2) return;
      e.preventDefault();
      if (listen?.action === "mouse" && e.type === "mousedown") {
        const id = "mouse" + e.button;
        if (!(id in bindings)) update({ ...bindings, [id]: "up" });
        cancel();
      }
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
        {Object.entries(bindings)
          .filter(([key]) => key.startsWith("mouse"))
          .map(([key, value]) => (
            <label key={key}>
              {"Mouse " + (Number(key.slice(5)) + 1)}
              <select
                aria-label={"Mouse " + (Number(key.slice(5)) + 1)}
                value={value}
                onChange={(e) =>
                  update({ ...bindings, [key]: e.target.value as Command })
                }
              >
                {Object.entries(options)
                  .filter(([id]) =>
                    [
                      "off",
                      "back",
                      "forward",
                      "up",
                      "view",
                      "address",
                      "find",
                    ].includes(id),
                  )
                  .map(([id, text]) => (
                    <option key={id} value={id}>
                      {text}
                    </option>
                  ))}
              </select>
              {!(key in mouseDefaults) && (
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
          <button
            className="outline"
            onClick={() =>
              listen?.action === "mouse" ? cancel() : start("mouse")
            }
          >
            {t("Tambah tombol")}
          </button>
          <button onClick={() => reset(true)}>
            <RotateCcw />
            {t("Reset")}
          </button>
        </div>
        <hr />
        {listen && (
          <div role="status" className="recording">
            <div>
              <b>
                {listen.action === "mouse"
                  ? t("Tombol mouse")
                  : options[listen.action]}
              </b>
              <small>{warning || t("Tekan tombol sekarang…")}</small>
            </div>
            <button onClick={cancel}>{t("Batal")} (Esc)</button>
          </div>
        )}
        <h3>
          <Keyboard size={18} />
          {t("Pintasan keyboard")}
        </h3>
        <small>
          {t("Klik pintasan untuk mengganti atau + untuk menambah.")}
        </small>
        {commands.map((action) => (
          <div className="keyrow" key={action} data-command={action}>
            <span>{options[action]}</span>
            <div className="keys">
              {Object.entries(bindings)
                .filter(([k, v]) => v === action && !k.startsWith("mouse"))
                .map(([k]) => (
                  <span className="keychip" key={k}>
                    <button
                      className="assign"
                      title={t("Ganti pintasan")}
                      onClick={() => start(action, k)}
                    >
                      {keyLabel(k)}
                    </button>
                    <button
                      aria-label={t("Hapus pintasan") + " " + keyLabel(k)}
                      onClick={() => {
                        const copy = { ...bindings };
                        clearKey(copy, k);
                        update(copy);
                        cancel();
                      }}
                    >
                      <X />
                    </button>
                  </span>
                ))}
              <button
                className="add-key"
                aria-label={t("Tambah pintasan") + " " + options[action]}
                onClick={() => start(action)}
              >
                +
              </button>
            </div>
          </div>
        ))}
        <button className="outline reset-keys" onClick={() => reset(false)}>
          <RotateCcw />
          {t("Reset pintasan keyboard")}
        </button>
      </div>
    </div>
  );
}
