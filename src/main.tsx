import { Preferences, readBindings, Bindings } from "./Preferences";
import { counted, t, locale, setLocale } from "./language";
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import {
  Layers,
  Settings2,
  LayoutDashboard,
  FolderOpen,
  FileStack,
  History,
  HardDrive,
  Brush,
  RefreshCw,
  FolderSearch,
  ScanLine,
  Pause,
  Play,
  X,
  ChevronRight,
  Clock3,
  Gauge,
  ArrowUpRight,
  Square,
  ChartNoAxesCombined,
  Trash2,
  ChartPie,
} from "lucide-react";
import {
  within,
  Drive,
  Summary,
  Progress,
  size,
  num,
  colors,
  Artwork,
} from "./lib";
import { Explorer } from "./Explorer";
import "./style.css";
const navigation = [
  ["home", "Ringkasan", LayoutDashboard],
  ["explore", "Penjelajah", FolderOpen],
  ["large", "File besar", FileStack],
  ["map", "Peta ruang", ChartPie],
  ["clean", "Pembersihan", Brush],
  ["history", "Riwayat", History],
] as const;
const modes = ["Eco", "Balanced", "Turbo"];
const info = [
  "Jeda lebih sering dengan prioritas rendah",
  "Pemindaian berprioritas rendah",
  "Tanpa jeda buatan",
];
const readLog = (): Summary[] => {
  try {
    return JSON.parse(localStorage.historyLog || "[]");
  } catch {
    return [];
  }
};
function App() {
  const [lang, setLang] = useState(locale().slice(0, 2));
  const [settings, showSettings] = useState(false);
  const [bindings, setBindings] = useState(readBindings);
  function update(value: Bindings) {
    localStorage.setItem("bindings", JSON.stringify(value));
    setBindings(value);
  }
  const [location, setLocation] = useState("");
  const [afterScan, setAfterScan] = useState("explore");
  const [browseKey, setBrowseKey] = useState(0);

  const running = useRef(false);
  const scanToken = useRef("");
  const [ignored, setIgnored] = useState<string[]>([]);
  async function ignore(paths: string[]) {
    if (!running.current || !paths.length) return;
    const token = scanToken.current;
    try {
      await invoke("ignore_folders", { paths, token });
      if (token !== scanToken.current || !running.current) return;
      setIgnored((old) => {
        const all = [...new Set([...old, ...paths])];
        return all.filter(
          (p) => !all.some((other) => other !== p && within(p, other)),
        );
      });
    } catch (e) {
      if (token === scanToken.current) toast(e);
    }
  }
  const [complete, setComplete] = useState("");
  function browse(path: string) {
    setLocation(path);
    setView("explore");
    setAfterScan("explore");
    setTarget("explore");
    setBrowseKey((k) => k + 1);
  }
  const [drives, setDrives] = useState<Drive[]>([]),
    [loading, setLoading] = useState(true);
  const [view, setView] = useState("home"),
    [summary, setSummary] = useState<Summary>(),
    [target, setTarget] = useState("explore");
  const [busy, setBusy] = useState(""),
    [progress, setProgress] = useState<Progress>(),
    [state, setState] = useState(0);
  const [mode, setMode] = useState(Number(localStorage.mode ?? 1)),
    [message, setMessage] = useState(""),
    [log, setLog] = useState(readLog);
  const [working, setWorking] = useState(false);
  const timer = useRef<number>(0);
  function toast(msg: unknown) {
    setMessage(t(String(msg)));
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setMessage(""), 6500);
  }
  function refresh() {
    setLoading(true);
    invoke<Drive[]>("drives")
      .then(setDrives)
      .catch(toast)
      .finally(() => setLoading(false));
  }
  useEffect(refresh, []);
  useEffect(() => {
    if (!busy) return;
    let active = true;
    const interval = window.setInterval(
      () =>
        invoke<Progress>("progress").then((x) => {
          if (active) setProgress(x);
        }),
      350,
    );
    return () => {
      active = false;
      window.clearInterval(interval);
    };
  }, [busy]);
  function control(m: number, s: number) {
    localStorage.mode = String(m);
    setMode(m);
    setState(s);
    if (busy) invoke("control", { mode: m, state: s }).catch(toast);
  }
  async function scan(root: string, next = "explore") {
    if (running.current) {
      browse(root);
      return;
    }
    if (working) return;
    running.current = true;
    scanToken.current = crypto.getRandomValues(new Uint32Array(4)).join("-");
    setIgnored([]);
    setSummary(undefined);
    setComplete("");

    browse(root);
    setAfterScan(next);
    setProgress(undefined);
    setBusy(root);
    setState(0);
    try {
      const result = await invoke<Summary>("start", {
        root,
        mode,
        token: scanToken.current,
      });
      result.time = Date.now();
      setIgnored(result.ignored ?? []);
      setSummary(result);
      setComplete(root);
      setTarget("explore");
      const entries = [result, ...readLog()].slice(0, 24);
      setLog(entries);
      try {
        localStorage.historyLog = JSON.stringify(entries);
      } catch {
        toast("Riwayat lokal tidak tersimpan");
      }
      refresh();
    } catch (e) {
      setIgnored([]);
      toast(e);
    } finally {
      running.current = false;
      setBusy("");
    }
  }
  useEffect(() => {
    if (!complete || busy) return;
    if (afterScan !== "explore" && location === complete && view === "explore")
      setView(afterScan);
    setAfterScan("explore");
    setComplete("");
    toast("Pemindaian selesai · " + complete);
  }, [complete, busy]);
  async function pick() {
    try {
      const path = await invoke<string | null>("pick");
      if (path) scan(path, target);
    } catch (e) {
      toast(e);
    }
  }
  function go(page: string) {
    setAfterScan("explore");
    if (page === "explore" && location) {
      setView(page);
      setTarget("explore");
      return;
    }
    if (!summary && page !== "home" && page !== "history") {
      if (busy) {
        toast("Fitur ini tersedia setelah pemindaian selesai.");
        return;
      }
      setTarget(page);
      setView("home");
      return;
    }
    if (page !== "explore" && page !== "home" && page !== "history" && summary)
      setLocation(summary.root);
    setView(page);
    setTarget("explore");
  }
  const directory =
    view === "explore" || view === "map" ? location : summary?.root || location;
  const indexed =
    summary &&
    !ignored.some((path) => within(directory, path)) &&
    (directory === summary.root ||
      directory.startsWith(summary.root.replace(/\\+$/, "") + "\\"));
  const activeSummary: Summary =
    indexed && summary
      ? summary
      : {
          root: directory,
          generation: 0,
          files: 0,
          folders: 0,
          bytes: 0,
          ms: 0,
          skipped: 0,
          top: [],
          time: 0,
        };
  const total = drives.reduce((a, d) => a + d.total, 0),
    used = total - drives.reduce((a, d) => a + d.free, 0);
  const title = (v: string) => t(navigation.find((n) => n[0] === v)?.[1] ?? "");
  const history = (entries: Summary[]) =>
    entries.map((x, i) => {
      const prev = !x.ignored?.length
        ? log.slice(i + 1).find((s) => s.root === x.root && !s.ignored?.length)
        : undefined;
      const delta = prev ? x.bytes - prev.bytes : 0;
      const changes = prev
        ? x.top
            .flatMap(([name, bytes]) => {
              const old = prev.top.find(([v]) => v === name);
              return old && bytes !== old[1]
                ? [{ name, d: bytes - old[1] }]
                : [];
            })
            .sort((a, b) => b.d - a.d)
            .slice(0, 5)
        : [];
      return (
        <article key={x.time} className="record">
          <div className="flex items-center gap-4">
            <div className="symbol">
              <FolderOpen />
            </div>
            <div className="flex-1 min-w-0">
              <b className="block truncate" title={x.root}>
                {x.root}
              </b>
              <small>
                {new Date(x.time).toLocaleString(locale())} ·{" "}
                {counted(x.files, "file")} · {x.ms} ms{" "}
                {x.skipped > 0 && t(" · Sebagian")}{" "}
                {!!x.ignored?.length && (
                  <span title={x.ignored.join("\n")}>
                    {" "}
                    · {x.ignored.length} {t("folder diabaikan")}
                  </span>
                )}
              </small>
            </div>
            <div className="text-right">
              <b>{size(x.bytes)}</b>
              {prev && (
                <small style={{ color: delta > 0 ? "#ffad7b" : "#61dcca" }}>
                  {delta > 0 ? "+" : delta < 0 ? "−" : ""}
                  {size(Math.abs(delta))}
                </small>
              )}
            </div>
            <button title={t("Pindai ulang")} onClick={() => scan(x.root)}>
              <RefreshCw />
            </button>
          </div>
          {view === "history" && changes.length > 0 && (
            <div className="changes">
              {changes.map((c) => (
                <small key={c.name}>
                  {c.name}{" "}
                  <b>
                    {c.d > 0 ? "+" : "−"}
                    {size(Math.abs(c.d))}
                  </b>
                </small>
              ))}
            </div>
          )}
        </article>
      );
    });
  return (
    <div
      className="app"
      onContextMenu={(e) => {
        if (!(e.target instanceof HTMLInputElement)) e.preventDefault();
      }}
    >
      <aside inert={settings}>
        <div className="logo">
          <span>
            <Layers size={24} strokeWidth={2.6} />
          </span>
          SpyDrive
        </div>
        <nav inert={working}>
          <h6>{t("Ruang kerja")}</h6>
          {navigation.map(([id, name, Icon]) => (
            <button
              key={id}
              disabled={!!busy && !["home", "history", "explore"].includes(id)}
              title={
                busy && !["home", "history", "explore"].includes(id)
                  ? t("Tersedia setelah pemindaian selesai")
                  : t(name)
              }
              className={
                (target !== "explore" && view === "home" ? target : view) === id
                  ? "active"
                  : ""
              }
              onClick={() => go(id)}
            >
              <Icon />
              {t(name)}
            </button>
          ))}
          <hr />
          {summary && (
            <button title={summary.root} onClick={() => browse(summary.root)}>
              <ScanLine />
              <span className="truncate">
                {t("Hasil")} {summary.root}
              </span>
            </button>
          )}
          <h6>{t("Drive lokal")}</h6>
          {drives.map((d, i) => (
            <button
              key={d.path}
              title={t("Jelajahi ") + d.path}
              onClick={() => browse(d.path)}
            >
              <HardDrive style={{ color: colors[i % 6] }} />
              <span className="truncate">
                {d.label || "Local Disk"} ({d.path[0]}:)
              </span>
            </button>
          ))}
        </nav>
        <footer>
          <h6>
            <Gauge />
            {t("Mode pemindaian")}
          </h6>
          <div>
            {modes.map((m, i) => (
              <button
                key={m}
                title={t(info[i])}
                className={i === mode ? "chosen" : ""}
                onClick={() => control(i, state)}
              >
                {m}
              </button>
            ))}
          </div>
          <button
            disabled={working}
            className="open-settings"
            title="Settings · Bahasa / Language"
            onClick={() => showSettings(true)}
          >
            <Settings2 />
            {t("Pengaturan")}
            <span>v0.4</span>
          </button>
        </footer>
      </aside>
      <main inert={working || settings} className={busy ? "has-scan" : ""}>
        {busy && (
          <div className="livebar">
            <div className="symbol">
              <ScanLine />
            </div>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-3">
                <b className="truncate" title={busy}>
                  {state === 2
                    ? t("Membatalkan")
                    : state === 1
                      ? t("Dijeda")
                      : t("Memindai")}{" "}
                  · {busy}
                </b>
                <small className="shrink-0">
                  {!!ignored.length && (
                    <span className="excluded" title={ignored.join("\n")}>
                      {ignored.length} {t("diabaikan")} ·{" "}
                    </span>
                  )}
                  {counted(progress?.count || 0, "item")} ·{" "}
                  {size(progress?.bytes || 0)} · {progress?.elapsed || 0}{" "}
                  {t("dtk")}
                </small>
              </div>
              <small className="truncate" title={progress?.folder}>
                {progress?.folder || t("Menyiapkan indeks…")}
              </small>
            </div>
            <button
              className="outline"
              onClick={() => browse(busy)}
              title={t("Kembali ke lokasi pemindaian")}
            >
              <FolderOpen />
              {t("Lihat")}
            </button>
            <button
              disabled={state === 2}
              className="outline"
              onClick={() => control(mode, state ? 0 : 1)}
            >
              {state ? <Play /> : <Pause />}
              {state ? t("Lanjut") : t("Jeda")}
            </button>
            <button
              disabled={state === 2}
              className="outline"
              onClick={() => control(mode, 2)}
            >
              <Square />
              {t("Batalkan")}
            </button>
            <div className={"track " + (state ? "paused" : "")}>
              <i />
            </div>
          </div>
        )}
        {view === "home" ? (
          <section className="home">
            <header>
              <div>
                <h1>
                  {target === "explore"
                    ? t("Ringkasan penyimpanan")
                    : title(target)}
                </h1>
                <p>
                  {busy
                    ? t("Buka drive lain tanpa menghentikan pemindaian.")
                    : t("Pilih drive atau folder untuk mulai memindai.")}
                </p>
              </div>
              <button
                className="outline"
                onClick={refresh}
                title={t("Segarkan drive")}
              >
                <RefreshCw className={loading ? "animate-spin" : ""} />
              </button>
              <button className="primary" onClick={pick}>
                <FolderSearch />
                {busy ? t("Buka folder") : t("Pindai folder")}
              </button>
            </header>
            <div className="hero card">
              <Artwork />
              <div className="totals">
                <div className="flex gap-2 items-center text-slate-300">
                  <ChartNoAxesCombined size={17} />
                  {t("Total ruang terpakai")}
                </div>
                <strong>{size(used)}</strong>{" "}
                <span>
                  {t("dari")} {size(total)}
                </span>
                <div className="meter">
                  {drives.map((d, i) => (
                    <i
                      key={d.path}
                      style={{
                        width: (100 * (d.total - d.free)) / (total || 1) + "%",
                        background: colors[i % 6],
                      }}
                    />
                  ))}
                </div>
                <div className="legend">
                  {drives.map((d, i) => (
                    <small key={d.path}>
                      <i style={{ background: colors[i % 6] }} />
                      {d.path[0]}: <b>{size(d.total - d.free)}</b>
                    </small>
                  ))}
                  <small>
                    <i />
                    {size(total - used)} {t("kosong")}
                  </small>
                </div>
              </div>
            </div>
            <h2>
              {t("Drive tersedia")} <em>{drives.length}</em>
            </h2>
            <div className="drives">
              {drives.map((d, i) => {
                const pct = 100 * (1 - d.free / d.total),
                  color = colors[i % 6];
                return (
                  <article key={d.path} className="card">
                    <div className="flex gap-3 items-center">
                      <span
                        className="symbol"
                        style={{ color, background: color + "19" }}
                      >
                        <HardDrive />
                      </span>
                      <div className="min-w-0">
                        <b className="block truncate">
                          {d.label || "Local Disk"} ({d.path[0]}:)
                        </b>
                        <small>
                          {size(d.total)} {t("kapasitas")}
                        </small>
                      </div>
                    </div>
                    <div className="space">
                      <div
                        className="ring"
                        style={{
                          background:
                            "conic-gradient(" +
                            color +
                            " " +
                            pct +
                            "%,#292f3c 0)",
                        }}
                      >
                        <b>{Math.round(pct)}%</b>
                      </div>
                      <div>
                        <b>{size(d.free)}</b>
                        <small>{t("tersedia")}</small>
                      </div>
                    </div>
                    <button onClick={() => scan(d.path, target)}>
                      <ScanLine />
                      {busy ? t("Jelajahi drive") : t("Pindai drive")}
                      <ChevronRight />
                    </button>
                  </article>
                );
              })}
            </div>
            {!drives.length && (
              <p>
                {loading
                  ? t("Memuat drive…")
                  : t("Tidak ada drive lokal yang terbaca.")}
              </p>
            )}
            <h2>
              {t("Pemindaian terakhir")}
              <button onClick={() => go("history")}>
                {t("Lihat riwayat")} <ArrowUpRight size={15} />
              </button>
            </h2>
            {log.length ? (
              history(log.slice(0, 3))
            ) : (
              <div className="empty">
                <Clock3 />
                {t("Belum ada pemindaian. Hasil pertama akan muncul di sini.")}
              </div>
            )}
          </section>
        ) : view === "history" ? (
          <section>
            <header>
              <div>
                <h1>{t("Riwayat pemindaian")}</h1>
                <p>
                  {t(
                    "24 hasil terakhir di perangkat ini. Perubahan dibandingkan dengan pemindaian lokasi yang sama.",
                  )}
                </p>
              </div>
              <button
                disabled={!log.length}
                className="outline"
                onClick={() => {
                  if (confirm(t("Hapus seluruh riwayat lokal?"))) {
                    localStorage.removeItem("historyLog");
                    setLog([]);
                  }
                }}
              >
                <Trash2 />
                {t("Hapus riwayat")}
              </button>
            </header>
            {log.length ? (
              history(log)
            ) : (
              <div className="empty">
                <History />
                {t("Belum ada pemindaian.")}
                <button className="outline" onClick={() => go("home")}>
                  {t("Pilih drive")}
                </button>
              </div>
            )}
          </section>
        ) : (
          directory && (
            <Explorer
              key={browseKey}
              location={directory}
              changeLocation={(path) => {
                setLocation(path);
                setAfterScan("explore");
              }}
              busy={busy}
              ignored={ignored}
              ignore={ignore}
              summary={activeSummary}
              view={view}
              title={title(view)!}
              go={go}
              notify={toast}
              rescan={() => scan(activeSummary.root, view)}
              working={setWorking}
              bindings={bindings}
              settings={settings}
              deleted={(totals) => {
                setSummary((current) =>
                  current ? { ...current, ...totals } : current,
                );
                refresh();
                toast(t("Item dihapus. Ukuran diperbarui."));
              }}
            />
          )
        )}
      </main>
      {settings && (
        <Preferences
          lang={lang}
          language={(v) => {
            setLocale(v);
            setLang(v);
            setMessage("");
          }}
          close={() => showSettings(false)}
          bindings={bindings}
          update={update}
        />
      )}
      {message && (
        <button className="toast" onClick={() => setMessage("")}>
          {message}
          <X />
        </button>
      )}
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
