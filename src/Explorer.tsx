import { Thumbnail } from "./Thumbnail";
import { Bindings, Command, keyCode, shortcut } from "./Preferences";
import { counted, t, locale } from "./language";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Search,
  X,
  Trash2,
  ArrowUp,
  ArrowDown,
  ChevronRight,
  ArrowLeft,
  ArrowRight,
  Folder,
  FolderOpen,
  File,
  FileArchive,
  FileImage,
  FileVideo,
  FileText,
  RefreshCw,
  MoreHorizontal,
  Copy,
  ExternalLink,
  Info,
  Eye,
  EyeOff,
  AlertTriangle,
  FolderMinus,
  LayoutGrid,
  List,
} from "lucide-react";
import {
  Summary,
  within,
  Page,
  Row,
  size,
  num,
  colors,
  reason,
  Badge,
  badges,
} from "./lib";
type Props = {
  settings: boolean;
  bindings: Bindings;
  summary: Summary;
  location: string;
  busy: string;
  ignored: string[];
  ignore: (paths: string[]) => Promise<void>;
  changeLocation: (p: string) => void;
  view: string;
  title: string;
  go: (v: string) => void;
  notify: (msg: unknown) => void;
  rescan: (folder?: string) => void;
  deleting: boolean;
  deleteItems: (rows: Row[], permanent: boolean) => Promise<void>;
  removed: string[];
};
function icon(r: Row) {
  if (r.dir) return <Folder color="#ffcc65" fill="#e8ae47" />;
  const ext = r.name.toLowerCase().split(".").pop()!;
  if (["zip", "rar", "7z", "gz"].includes(ext))
    return <FileArchive color="#dba8fd" />;
  if (["mp4", "mkv", "avi", "mov"].includes(ext))
    return <FileVideo color="#fa938a" />;
  if (["jpg", "gif", "jpeg", "png", "webp"].includes(ext))
    return <FileImage color="#77dfc5" />;
  return ["log", "txt", "pdf", "docx"].includes(ext) ? (
    <FileText color="#8ab6ff" />
  ) : (
    <File />
  );
}
export function Explorer({
  summary: s,
  location,
  busy,
  ignored,
  ignore,
  changeLocation,
  view,
  title,
  go,
  notify,
  rescan,
  deleting,
  deleteItems,
  removed,
  bindings,
  settings,
}: Props) {
  const [gridMode, setGridMode] = useState(
    () => localStorage.getItem("fileView") === "grid",
  );
  const viewable = ["explore", "large", "clean"].includes(view);
  const grid = gridMode && viewable;
  function layout(value: boolean) {
    setGridMode(value);
    localStorage.setItem("fileView", value ? "grid" : "list");
  }
  function hint(label: string, cmd: Command) {
    const keys = shortcut(bindings, cmd);
    return keys ? label + " (" + keys + ")" : label;
  }
  const preview = s.generation === 0;
  const excluded = (path: string) => ignored.some((root) => within(path, root));
  const insideIgnored = excluded(location);
  const [marked, setMarked] = useState<string[]>([]);
  function toggle(path: string) {
    setMarked((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path],
    );
  }
  function skip(paths: string[]) {
    setMenu(undefined);
    setMarked([]);
    void ignore(paths);
  }
  const live =
    !!busy &&
    !insideIgnored &&
    (location === busy || location.startsWith(busy.replace(/\\+$/, "") + "\\"));
  const [trail, setTrail] = useState<string[]>([]),
    [forward, setForward] = useState<string[]>([]);
  const [failure, setFailure] = useState("");
  const [reload, setReload] = useState(0);
  const lastLoad = useRef("");
  const lastRemoval = useRef(removed);
  const [address, edit] = useState<string | null>(null);
  const addressInput = useRef<HTMLInputElement>(null);
  const addressVersion = useRef(0);
  function focusAddress() {
    if (!folder) return;
    edit(location);
    addressInput.current?.select();
  }
  useEffect(() => {
    edit(null);
    addressVersion.current++;
  }, [location, view]);
  async function submitAddress() {
    if (!address) return;
    const version = ++addressVersion.current;
    try {
      const path = await invoke<string>("resolve_folder", { input: address });
      if (version !== addressVersion.current) return;
      edit(null);
      if (map) go("explore");
      navigate(path);
    } catch (err) {
      if (version === addressVersion.current) {
        notify(err);
        addressInput.current?.select();
      }
    }
  }
  const crumbBar = useRef<HTMLDivElement>(null);
  function sizeLabel(r: Row) {
    if (r.dir && (r.ignored || excluded(r.path))) return t("Diabaikan");
    if (r.dir && !r.started) return live ? t("Menunggu…") : t("Belum dipindai");
    return (r.partial || !r.done ? "≥ " : "") + size(r.size);
  }
  const [search, setSearch] = useState(""),
    [term, setTerm] = useState(""),
    [min, setMin] = useState(0),
    [safety, setSafety] = useState(""),
    [hidden, setHidden] = useState(true);
  const [order, setOrder] = useState("size"),
    [desc, setDesc] = useState(true);
  const [page, setPage] = useState<Page>(),
    [offset, setOffset] = useState(0),
    [chosen, setChosen] = useState<Row[]>([]),
    [menu, setMenu] = useState<{ x: number; y: number; r: Row }>(),
    [detail, setDetail] = useState<Row>();
  const selected = chosen.at(-1);
  const anchor = useRef<number | undefined>(undefined);
  const clicking = useRef(false);
  function select(r?: Row) {
    anchor.current = r?.id;
    setChosen(r ? [r] : []);
  }
  function includes(r: Row) {
    return chosen.some((x) => x.id === r.id && x.path === r.path);
  }
  function group(r: Row) {
    return includes(r) ? chosen : [r];
  }
  function choose(r: Row, ctrl: boolean, shift: boolean) {
    if (!preview && shift && anchor.current !== undefined) {
      const a = rows.findIndex((x) => x.id === anchor.current);
      const b = rows.indexOf(r);
      if (a >= 0 && b >= 0) {
        const range = rows.slice(Math.min(a, b), Math.max(a, b) + 1);
        if (b < a) range.reverse();
        setChosen(
          ctrl
            ? [...chosen.filter((x) => !range.includes(x)), ...range]
            : range,
        );
        return;
      }
    }
    if (!preview && ctrl) {
      anchor.current = r.id;
      setChosen(
        includes(r) ? chosen.filter((x) => x.id !== r.id) : [...chosen, r],
      );
    } else select(r);
  }
  const input = useRef<HTMLInputElement>(null);
  const map = view === "map",
    folder = view === "explore" || map;

  function clear() {
    setSearch("");
    setTerm("");
    setMin(0);
    setSafety("");
    setOffset(0);
  }
  useEffect(() => {
    const h = setTimeout(() => setTerm(search.trim()), 200);
    return () => clearTimeout(h);
  }, [search]);
  useEffect(() => {
    clear();
    setOrder("size");
    setDesc(true);
    setDetail(undefined);
    setMenu(undefined);
    if (!folder) {
      setTrail([]);
      setForward([]);
    }
  }, [view]);
  const query = JSON.stringify({
    view: map ? "explore" : view,
    parent: 0,
    term,
    safety,
    min,
    order,
    desc,
    hidden,
  });
  useEffect(() => {
    setOffset(0);
    setMarked([]);
    select(undefined);
    setMenu(undefined);
    setDetail(undefined);
  }, [query, location, s.generation]);
  useEffect(() => {
    let active = true,
      timer = 0;
    // Keep scroll position and any new selection when a background job finishes.
    const updating = lastRemoval.current !== removed && removed.length > 0;
    lastRemoval.current = removed;
    if (!updating) {
      setPage(undefined);
      select(undefined);
    }
    setMenu(undefined);
    setFailure("");
    async function load() {
      if (!active) return;
      const key = JSON.stringify([location, reload, s.generation, live]);
      try {
        const p = await invoke<Page>("page", {
          generation: s.generation,
          query: JSON.parse(query),
          offset,
          location,
          reload: lastLoad.current !== key,
        });
        if (!active) return;
        lastLoad.current = key;
        if (offset > 0 && offset >= p.total) {
          setOffset(Math.max(0, offset - (map ? 24 : 120)));
          return;
        }
        if (updating) {
          setChosen((old) =>
            old.flatMap((x) =>
              p.rows.filter((r) => r.id === x.id && r.path === x.path),
            ),
          );
        }
        setPage(p);
        setDetail((old) =>
          old ? p.rows.find((r) => r.path === old.path) || old : old,
        );
        if (preview && live) timer = window.setTimeout(load, 420);
      } catch (err) {
        if (active) {
          setFailure(t(String(err)));
          setPage(undefined);
          select(undefined);
        }
      }
    }
    load();
    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, [query, offset, s.generation, location, live, reload, removed]);
  useEffect(() => {
    if (!removed.length) return;
    const kept = (p: string) => !removed.some((root) => within(p, root));
    setTrail((old) => old.filter(kept));
    setForward((old) => old.filter(kept));
    setDetail((old) => (old && kept(old.path) ? old : undefined));
  }, [removed]);
  function navigate(path: string) {
    if (!folder) go("explore");
    if (location !== path) {
      setTrail([...trail, location]);
      setForward([]);
    }
    clear();
    changeLocation(path);
    setDetail(undefined);
    setMenu(undefined);
  }
  function move(back: boolean) {
    const a = back ? trail : forward;
    if (!a.length) return;
    setTrail(back ? trail.slice(0, -1) : [...trail, location]);
    setForward(back ? [...forward, location] : forward.slice(0, -1));
    changeLocation(a.at(-1)!);
    clear();
  }
  const blocked = (r: Row) =>
    preview ||
    s.cached ||
    r.ignored ||
    excluded(r.path) ||
    r.partial ||
    r.safety === "Protected";

  async function act(r: Row, kind: string) {
    setMenu(undefined);
    if (kind === "open" && r.dir) {
      navigate(r.path);
      return;
    }
    if (kind === "copy") {
      try {
        await navigator.clipboard.writeText(r.path);
        notify(t("Lokasi disalin"));
      } catch {
        notify(t("Gagal menyalin lokasi"));
      }
      return;
    }
    if ((kind === "trash" || kind === "permanent") && s.cached) {
      notify(t("Perbarui indeks sebelum menghapus."));
      return;
    }
    if ((kind === "trash" || kind === "permanent") && preview) {
      notify(t("Penghapusan tersedia setelah lokasi selesai dipindai."));
      return;
    }
    if (kind === "trash" || kind === "permanent") {
      const targets = group(r);
      if (deleting) {
        notify(t("Tunggu operasi sebelumnya"));
        return;
      }
      if (targets.some(blocked)) {
        notify(t("Item dilindungi atau hasil belum lengkap."));
        return;
      }
      await deleteItems(targets, kind === "permanent");
      return;
    }
    if (
      kind === "google" &&
      !confirm(
        t("Kirim nama “") +
          r.name +
          t(
            "” ke Google untuk mencari panduan penghapusan? Lokasi folder tidak disertakan.",
          ),
      )
    )
      return;
    try {
      await invoke("action", {
        id: r.id,
        expected: r.path,
        generation: s.generation,
        kind,
      });
    } catch (e) {
      notify(e);
    }
  }
  useEffect(() => {
    if (settings) return;
    function run(command?: Command) {
      if (!command || command === "off") return false;
      switch (command) {
        case "back":
          if (trail.length) move(true);
          else if (up) navigate(up[0]);
          break;
        case "forward":
          move(false);
          break;
        case "up":
          if (up) navigate(up[0]);
          break;
        case "find":
          input.current?.focus();
          input.current?.select();
          break;
        case "address":
          focusAddress();
          break;
        case "view":
          if (viewable) layout(!grid);
          break;
        case "refresh":
          if (preview) setReload((v) => v + 1);
          else rescan();
          break;
        case "selectAll":
          if (!map && !preview && rows.length) {
            anchor.current = rows[0].id;
            setChosen(rows);
          }
          break;
        case "open":
        case "trash":
        case "permanent":
        case "copy":
          if (selected) void act(selected, command);
          break;
        case "previous":
        case "next":
        case "left":
        case "right": {
          if (map || !rows.length) return false;
          const cards = document.querySelectorAll<HTMLElement>(".table .item");
          const index = rows.findIndex((r) => r.id === selected?.id);
          if (!grid && (command === "left" || command === "right"))
            return false;
          const columns = grid
            ? Math.max(
                1,
                Array.from(cards).filter(
                  (el) => el.offsetTop === cards[0].offsetTop,
                ).length,
              )
            : 1;
          const delta =
            command === "previous"
              ? -columns
              : command === "next"
                ? columns
                : command === "left"
                  ? -1
                  : 1;
          const dest =
            index === -1
              ? 0
              : Math.max(0, Math.min(rows.length - 1, index + delta));
          cards[dest]?.focus();
          select(rows[dest]);
          break;
        }
      }
      return true;
    }
    function mouse(e: MouseEvent) {
      if (e.button === 0 || e.button === 2 || detail || menu) return;
      const cmd = bindings["mouse" + e.button];
      if (!cmd || cmd === "off") return;
      e.preventDefault();
      if (e.type === "mousedown") run(cmd);
    }
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        addressVersion.current++;
        edit(null);
        if (!menu && !detail && address === null) select(undefined);
        setMarked([]);
        setMenu(undefined);
        setDetail(undefined);
        return;
      }
      if (detail || menu) {
        if (e.key === "F5") e.preventDefault();
        return;
      }
      if (e.defaultPrevented || e.isComposing || e.metaKey) return;
      const cmd = bindings[keyCode(e)];
      const editing =
        (e.target instanceof HTMLInputElement &&
          e.target.type !== "checkbox") ||
        e.target instanceof HTMLSelectElement;
      // Plain keys always belong to text fields, even after custom remapping.
      const modified = e.ctrlKey || e.altKey || /^F\d+$/.test(e.key);
      if (
        editing &&
        (!modified || !["address", "find", "view"].includes(cmd))
      ) {
        if (e.key === "F5") e.preventDefault();
        return;
      }
      if (cmd === "copy" && window.getSelection()?.toString()) return;
      if (e.key === "Enter" && e.target instanceof HTMLButtonElement) return;
      if (
        e.key === "F5" ||
        e.key === "Backspace" ||
        (e.altKey && ["ArrowLeft", "ArrowRight"].includes(e.key))
      )
        e.preventDefault();
      if (!cmd || cmd === "off") return;
      if (e.repeat && !["next", "previous", "left", "right"].includes(cmd)) {
        e.preventDefault();
        return;
      }
      if (run(cmd)) e.preventDefault();
    };
    window.addEventListener("keydown", key);
    const types = ["mousedown", "mouseup", "auxclick"] as const;
    for (const type of types) window.addEventListener(type, mouse, true);
    return () => {
      window.removeEventListener("keydown", key);
      for (const type of types) window.removeEventListener(type, mouse, true);
    };
  });
  function sort(field: string) {
    setOrder(field);
    setDesc(order === field ? !desc : field !== "name");
  }
  function actions(r: Row) {
    const targets = group(r);
    const count = targets.length > 1 ? " (" + targets.length + ")" : "";
    const paths = marked.includes(r.path) ? marked : [r.path];
    return (
      <>
        {live && r.dir && (
          <>
            <button
              className="exclude-action"
              disabled={excluded(r.path) || r.ignored}
              onClick={() => skip(paths)}
            >
              <FolderMinus />
              {excluded(r.path) || r.ignored
                ? t("Sudah diabaikan")
                : paths.length > 1
                  ? t("Abaikan ") + paths.length + t(" folder untuk scan ini")
                  : t("Abaikan untuk scan ini")}
            </button>
            <hr />
          </>
        )}
        <button onClick={() => act(r, "open")}>
          <ExternalLink />
          {t("Buka")}
        </button>
        <button
          onClick={() =>
            navigate(r.path.slice(0, Math.max(3, r.path.lastIndexOf("\\"))))
          }
        >
          <Folder />
          {t("Buka folder induk")}
        </button>
        <button onClick={() => act(r, "reveal")}>
          <FolderOpen />
          {t("Lihat di Windows Explorer")}
        </button>
        <button onClick={() => act(r, "copy")}>
          <Copy />
          {t("Salin lokasi")}
        </button>
        <button
          onClick={() => {
            setMenu(undefined);
            setDetail(r);
          }}
        >
          <Info />
          {t("Info keamanan")}
        </button>
        <button onClick={() => act(r, "google")}>
          <Search />
          {t("Cari di Google")}
        </button>
        {!busy && !deleting && r.dir && folder && (
          <button
            onClick={() => {
              setMenu(undefined);
              rescan(r.path);
            }}
          >
            <RefreshCw />
            {t("Pindai folder ini saja")}
          </button>
        )}
        {!preview && (
          <>
            <hr />
            <button
              disabled={deleting || targets.some(blocked)}
              onClick={() => act(r, "trash")}
            >
              <Trash2 />
              Recycle Bin{count} <small>{shortcut(bindings, "trash")}</small>
            </button>
            <button
              disabled={deleting || targets.some(blocked)}
              className="danger"
              onClick={() => act(r, "permanent")}
            >
              <Trash2 />
              {t("Hapus permanen")}
              {count} <small>{shortcut(bindings, "permanent")}</small>
            </button>
          </>
        )}
      </>
    );
  }
  const popup = (r: Row, x: number, y: number) => {
    if (!marked.includes(r.path)) setMarked([]);
    if (!includes(r)) select(r);
    setMenu({
      x: Math.min(x, innerWidth - 290),
      y: Math.min(y, innerHeight - 416),
      r,
    });
  };
  const full = !folder || (!!term && !preview);
  const skipped = page?.skipped ?? s.skipped;
  const hasPage = !!page;
  useEffect(() => {
    const bar = crumbBar.current;
    if (bar && hasPage) bar.scrollLeft = bar.scrollWidth;
  }, [location, hasPage]);
  const up =
    page?.crumbs.at(-2) ??
    (folder && location.length > 3
      ? ([
          location.slice(0, Math.max(3, location.lastIndexOf("\\"))),
          "",
        ] as const)
      : undefined);
  const rows = page?.rows || [];
  return (
    <section className="explorer">
      <header>
        <div>
          <h1>{title}</h1>
          {preview ? (
            <p className="truncate" title={location}>
              {insideIgnored
                ? t(
                    "Folder ini diabaikan · isinya tidak masuk hasil pemindaian",
                  )
                : live
                  ? t(
                      "Klik kanan atau centang folder untuk mengabaikannya pada scan ini.",
                    )
                  : busy
                    ? t("Di luar pemindaian · ukuran folder belum dihitung")
                    : t(
                        "Jelajah cepat · pindai untuk menghitung seluruh subfolder",
                      )}
            </p>
          ) : (
            <p className="truncate" title={s.root}>
              {s.root} · {size(s.bytes)} {t("logis")} ·{" "}
              {counted(s.files, "file")} · {counted(s.folders, "folder")} ·{" "}
              {(s.ms / 1000).toFixed(2)} {t("dtk")}
              {!!s.report?.reused && !s.cached && (
                <>
                  {" "}
                  · {counted(s.report.reused, "file")} {t("digunakan kembali")}
                </>
              )}
            </p>
          )}
        </div>
        <button className="outline" onClick={() => go("home")}>
          {t("Ganti drive")}
        </button>
        <button
          className="primary"
          disabled={deleting}
          onClick={() => (busy ? setReload((x) => x + 1) : rescan())}
        >
          <RefreshCw />
          {busy
            ? t("Segarkan")
            : preview
              ? t("Pindai lokasi")
              : s.cached
                ? t("Perbarui indeks")
                : t("Pindai ulang")}
        </button>
      </header>
      {s.cached && (
        <small className="warn">
          {t("Indeks tersimpan")} · {new Date(s.time).toLocaleString(locale())}{" "}
          · {t("Perbarui indeks sebelum menghapus.")}
        </small>
      )}
      {s.saved === false && !ignored.length && (
        <small className="warn">
          {t("Indeks tidak tersimpan. Hasil hanya tersedia di sesi ini.")}
        </small>
      )}
      {!busy && !!ignored.length && !preview && (
        <small className="warn" title={ignored.join("\n")}>
          <FolderMinus size={15} />
          {ignored.length} {t("folder diabaikan. Total tidak mencakup isinya.")}
        </small>
      )}
      {!!skipped && (
        <small
          className="warn"
          title={t(
            "Termasuk akses ditolak, reparse point, atau nama yang tidak didukung",
          )}
        >
          <AlertTriangle size={15} />
          {num(skipped)}{" "}
          {t("item dilewati. Tanda ≥ menunjukkan ukuran sebagian.")}
        </small>
      )}
      {view === "clean" && (
        <p>
          {t(
            "Periksa setiap kandidat sebelum menghapus. Folder dan isinya dapat muncul bersamaan.",
          )}
        </p>
      )}
      {folder && (
        <div className="crumbs">
          <button
            title={hint(t("Mundur"), "back")}
            disabled={!trail.length && !up}
            onClick={() => (trail.length ? move(true) : up && navigate(up[0]))}
          >
            <ArrowLeft />
          </button>
          <button
            title={hint(t("Maju"), "forward")}
            disabled={!forward.length}
            onClick={() => move(false)}
          >
            <ArrowRight />
          </button>
          <button
            title={hint(t("Folder induk"), "up")}
            disabled={!up}
            onClick={() => up && navigate(up[0])}
          >
            <ArrowUp />
          </button>
          {address !== null ? (
            <input
              className="address"
              aria-label={t("Alamat folder")}
              ref={addressInput}
              autoFocus
              spellCheck={false}
              onFocus={(e) => e.target.select()}
              value={address}
              onChange={(e) => {
                addressVersion.current++;
                edit(e.target.value);
              }}
              onBlur={() => {
                addressVersion.current++;
                edit(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  void submitAddress();
                }
              }}
            />
          ) : (
            <div
              className="address-bar"
              ref={crumbBar}
              title={hint(location, "address")}
              onClick={(e) => {
                if (!(e.target as Element).closest("button")) focusAddress();
              }}
            >
              {page?.crumbs.map(([id, name], i) => (
                <span key={id}>
                  {i !== 0 && <ChevronRight size={13} />}
                  <button title={name} onClick={() => navigate(id)}>
                    {name}
                  </button>
                </span>
              ))}
            </div>
          )}
        </div>
      )}
      <div className="filters">
        <label>
          <Search />
          <input
            ref={input}
            placeholder={
              preview
                ? t("Cari dalam folder ini · *.zip, ext:mp4")
                : t("Cari seluruh indeks · *.zip, ext:mp4, path:…")
            }
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
          {search && (
            <button onClick={() => setSearch("")}>
              <X />
            </button>
          )}
        </label>
        <select
          aria-label={t("Ukuran minimum")}
          value={min}
          onChange={(e) => setMin(+e.target.value)}
        >
          <option value={0}>{t("Semua ukuran")}</option>
          {[10, 100, 500, 1024, 5120, 10240].map((v) => (
            <option key={v} value={v * 1048576}>
              ≥ {size(v * 1048576)}
            </option>
          ))}
        </select>
        <select
          aria-label={t("Keamanan")}
          value={safety}
          onChange={(e) => setSafety(e.target.value)}
        >
          <option value="">{t("Semua status")}</option>
          {Object.entries(badges)
            .filter(
              ([id]) =>
                view !== "clean" || ["Conditional", "Safe"].includes(id),
            )
            .map(([id, [label]]) => (
              <option key={id} value={id}>
                {t(label)}
              </option>
            ))}
        </select>
        <button
          className="outline"
          title={
            hidden
              ? t("Sembunyikan item tersembunyi")
              : t("Tampilkan item tersembunyi")
          }
          onClick={() => setHidden(!hidden)}
        >
          {hidden ? <Eye /> : <EyeOff />}
        </button>
        {viewable && (
          <div className="view-switch" role="group" aria-label={t("Tampilan")}>
            <button
              title={hint(t("Daftar"), "view")}
              aria-label={t("Daftar")}
              aria-pressed={!grid}
              onClick={() => layout(false)}
            >
              <List />
            </button>
            <button
              title={hint(t("Thumbnail"), "view")}
              aria-label={t("Thumbnail")}
              aria-pressed={grid}
              onClick={() => layout(true)}
            >
              <LayoutGrid />
            </button>
          </div>
        )}
      </div>
      {failure ? (
        <div className="empty">
          <AlertTriangle />
          <span>{failure}</span>
          <button className="outline" onClick={() => navigate(s.root)}>
            {t("Ke akar")}
          </button>
        </div>
      ) : map ? (
        <div className="tree">
          {!rows.length ? (
            <div className="empty">
              {page ? t("Tidak ada item") : t("Memuat…")}
            </div>
          ) : (
            <Tiles
              rows={rows.slice(0, 24)}
              depth={0}
              open={(r) => (r.dir ? navigate(r.path) : setDetail(r))}
              menu={popup}
            />
          )}
        </div>
      ) : (
        <div className={grid ? "table gallery" : "table"} key={query + offset}>
          <div className="line head">
            {[
              ["name", t("Nama")],
              ["size", t("Ukuran")],
              ["files", t("File")],
              ["modified", t("Diubah")],
              ["", t("Keamanan")],
            ].map(([id, label]) => (
              <button key={t(label)} disabled={!id} onClick={() => sort(id)}>
                {t(label)}
                {order === id && (desc ? <ArrowDown /> : <ArrowUp />)}
              </button>
            ))}
          </div>
          {rows.map((r) => (
            <div
              tabIndex={0}
              key={r.id}
              className={
                "line item " +
                ((marked.length ? marked.includes(r.path) : includes(r))
                  ? "selected"
                  : "")
              }
              onFocus={(e) => {
                if (
                  !clicking.current &&
                  e.target === e.currentTarget &&
                  !includes(r)
                )
                  select(r);
              }}
              onMouseDown={(e) => {
                if (e.ctrlKey || e.shiftKey || e.button === 2)
                  e.preventDefault();
              }}
              onClick={(e) => {
                if (!(e.target as Element).closest("button,input")) {
                  clicking.current = true;
                  e.currentTarget.focus();
                  clicking.current = false;
                  if (e.ctrlKey && live && r.dir && !excluded(r.path))
                    toggle(r.path);
                  else setMarked([]);
                  choose(r, e.ctrlKey, e.shiftKey);
                }
              }}
              onDoubleClick={() => act(r, "open")}
              onContextMenu={(e) => popup(r, e.clientX, e.clientY)}
            >
              {grid && (
                <Thumbnail
                  key={JSON.stringify([r.path, r.modified, r.size])}
                  row={r}
                  generation={s.generation}
                >
                  {icon(r)}
                </Thumbnail>
              )}
              <div className="filename" title={r.path}>
                {live && r.dir && !excluded(r.path) && (
                  <input
                    className="mark-folder"
                    type="checkbox"
                    aria-label={t("Pilih ") + r.name + t(" untuk diabaikan")}
                    title={t("Pilih untuk diabaikan")}
                    checked={marked.includes(r.path)}
                    onDoubleClick={(e) => e.stopPropagation()}
                    onChange={() => toggle(r.path)}
                  />
                )}
                {!grid && icon(r)}
                <div className="min-w-0">
                  <span className="block truncate">{r.name}</span>
                  {full && <small className="truncate">{r.path}</small>}
                </div>
              </div>
              <div className="file-size">
                <span
                  className={
                    r.dir && excluded(r.path)
                      ? "excluded"
                      : r.done
                        ? ""
                        : r.started
                          ? "growing"
                          : "waiting"
                  }
                  title={
                    r.dir && excluded(r.path)
                      ? t("Dikecualikan dari pemindaian ini")
                      : r.done
                        ? r.partial
                          ? t("Sebagian")
                          : t("Selesai")
                        : r.started
                          ? t("Sedang dihitung")
                          : t("Ukuran belum diketahui")
                  }
                >
                  {sizeLabel(r)}
                </span>
                <div className="bar">
                  <i
                    style={{
                      width:
                        Math.min(
                          100,
                          (100 * (r.dir && excluded(r.path) ? 0 : r.size)) /
                            ((full ? s.bytes : page?.max) || 1),
                        ) + "%",
                    }}
                  />
                </div>
              </div>
              {!grid && (
                <>
                  <small>
                    {r.dir && r.started && !excluded(r.path)
                      ? num(r.files)
                      : "—"}
                  </small>
                  <small>
                    {r.modified
                      ? new Date(r.modified * 1000).toLocaleDateString(locale())
                      : "—"}
                  </small>
                </>
              )}
              <Badge
                row={r}
                click={() => setDetail(r)}
                google={() => act(r, "google")}
              />
              <button
                className="item-actions"
                title={t("Tindakan")}
                onDoubleClick={(e) => e.stopPropagation()}
                onClick={(e) =>
                  popup(r, e.clientX || innerWidth - 290, e.clientY || 90)
                }
              >
                <MoreHorizontal />
              </button>
            </div>
          ))}
          {!rows.length && (
            <div className="empty">
              {page ? t("Tidak ada item yang cocok") : t("Memuat indeks…")}
            </div>
          )}
        </div>
      )}
      <div className="status">
        {live && marked.length > 0 ? (
          <>
            <button className="exclude-action" onClick={() => skip(marked)}>
              <FolderMinus />
              {t("Abaikan")} {counted(marked.length, "folder")}
            </button>
            <button onClick={() => setMarked([])}>{t("Batal")}</button>
          </>
        ) : chosen.length > 1 ? (
          <>
            <small>
              {counted(chosen.length, "item")} {t("dipilih")}
            </small>
            {chosen.some(blocked) ? (
              <small className="warn truncate">
                {s.cached
                  ? t("Perbarui indeks sebelum menghapus.")
                  : t(
                      "Batalkan pilihan item yang dilindungi atau belum lengkap.",
                    )}
              </small>
            ) : (
              <small className="truncate">
                {hint(t("Hapus permanen"), "permanent")}
              </small>
            )}
            <button
              className="exclude-action"
              title={hint("Recycle Bin", "trash")}
              disabled={deleting || chosen.some(blocked)}
              onClick={() => act(chosen[0], "trash")}
            >
              <Trash2 />
              Recycle Bin
            </button>
            <button
              title={t("Batalkan pilihan")}
              onClick={() => select(undefined)}
            >
              <X />
            </button>
          </>
        ) : (
          <small className="truncate" title={selected?.path}>
            {map
              ? t("Luas relatif ") +
                Math.min(24, rows.length) +
                t(" item pada halaman ini")
              : selected?.path ||
                (preview
                  ? t("Jelajah baca-saja")
                  : t(
                      "Ctrl+klik atau Shift+klik untuk memilih beberapa item",
                    )) +
                  " · " +
                  hint(t("Cari"), "find")}
          </small>
        )}
        {!marked.length && chosen.length === 1 && selected && (
          <button
            title={t("Salin lokasi")}
            onClick={() => act(selected, "copy")}
          >
            <Copy />
          </button>
        )}
        <span />
        {page && (
          <small>
            {page.total ? num(offset + 1) : 0}–
            {num(offset + (map ? Math.min(24, rows.length) : rows.length))}{" "}
            {t("dari")} {num(page.total)}
          </small>
        )}
        <button
          disabled={!offset}
          onClick={() => setOffset(Math.max(0, offset - (map ? 24 : 120)))}
        >
          <ArrowLeft />
        </button>
        <button
          disabled={!page || offset + (map ? 24 : 120) >= page.total}
          onClick={() => setOffset(offset + (map ? 24 : 120))}
        >
          <ArrowRight />
        </button>
      </div>
      {menu && (
        <div className="cover" onMouseDown={() => setMenu(undefined)}>
          <div
            className="menu"
            onMouseDown={(e) => e.stopPropagation()}
            style={{ top: menu.y, left: menu.x }}
          >
            {actions(menu.r)}
          </div>
        </div>
      )}
      {detail && (
        <div className="cover dim" onMouseDown={() => setDetail(undefined)}>
          <div className="card detail" onMouseDown={(e) => e.stopPropagation()}>
            <header>
              <h2>{t("Info keamanan")}</h2>
              <button onClick={() => setDetail(undefined)}>
                <X />
              </button>
            </header>
            <b>{detail.name}</b>
            <small>{detail.path}</small>
            <small>
              {sizeLabel(detail)}{" "}
              {detail.started && " · " + counted(detail.files, "file")}
            </small>
            <div className={"badge " + detail.safety}>
              {t(badges[detail.safety][0])}
            </div>
            <p>{t(reason(detail))}</p>
            <small>
              {t(
                "Penilaian berdasarkan aturan lokal. Periksa kembali sebelum menghapus.",
              )}
            </small>
            <button className="outline" onClick={() => act(detail, "google")}>
              <Search />
              {t("Cari di Google")}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
type TileProps = {
  rows: Row[];
  depth: number;
  open: (r: Row) => void;
  menu: (r: Row, x: number, y: number) => void;
};
function Tiles({ rows, depth, open, menu }: TileProps) {
  const r = rows[0];
  if (rows.length === 1)
    return (
      <button
        style={{
          background: colors[r.id % 6] + "30",
          borderColor: colors[r.id % 6] + "70",
        }}
        title={r.path + " · " + size(r.size)}
        onClick={() => open(r)}
        onContextMenu={(e) => menu(r, e.clientX, e.clientY)}
      >
        <b>{r.name}</b>
        <small>{size(r.size)}</small>
      </button>
    );
  const total = rows.reduce((v, x) => v + (x.size || 1), 0);
  let n = 1,
    a = r.size || 1;
  while (n < rows.length - 1 && a < total * 0.45) a += rows[n++].size || 1;
  return (
    <div style={{ flexDirection: depth % 2 ? "column" : "row" }}>
      {[rows.slice(0, n), rows.slice(n)].map((part, i) => (
        <div key={i} style={{ flex: i ? total - a : a }}>
          <Tiles rows={part} depth={depth + 1} open={open} menu={menu} />
        </div>
      ))}
    </div>
  );
}
