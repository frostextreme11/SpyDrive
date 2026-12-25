import { t, locale } from "./language";
import {
  Search,
  ShieldAlert,
  ShieldCheck,
  ShieldQuestion,
  ShieldX,
  TriangleAlert,
} from "lucide-react";
export type Drive = {
  path: string;
  label: string;
  free: number;
  total: number;
};
export function within(path: string, root: string) {
  return path === root || path.startsWith(root.replace(/\\+$/, "") + "\\");
}
export type Saved = { root: string; time: number; bytes: number };
export type Summary = {
  cached?: boolean;
  saved?: boolean;
  report?: {
    previousBytes: number;
    comparedAt: number;
    incomplete: boolean;
    reused: number;
    changes: { path: string; before: number; after: number; exists: boolean }[];
  };
  ignored?: string[];
  root: string;
  bytes: number;
  files: number;
  folders: number;
  ms: number;
  skipped: number;
  generation: number;
  top: [string, number][];
  time: number;
};
export type Progress = {
  count: number;
  bytes: number;
  elapsed: number;
  folder: string;
  skipped: number;
};
export type Row = {
  ignored?: boolean;
  name: string;
  path: string;
  size: number;
  modified: number;
  safety: keyof typeof badges;
  dir: boolean;
  partial: boolean;
  started: boolean;
  done: boolean;
  id: number;
  parent: number;
  files: number;
};
export type Page = {
  rows: Row[];
  total: number;
  crumbs: [string, string][];
  skipped: number;
  max: number;
};
export const badges = {
  Safe: [
    "Risiko rendah",
    ShieldCheck,
    "Cache ikon atau thumbnail Windows berusia lebih dari 7 hari. Windows dapat membuatnya lagi. Lewati jika sedang digunakan.",
  ],
  Conditional: [
    "Bersyarat",
    ShieldAlert,
    "Periksa isi dan tutup aplikasi terkait. Pastikan data bisa dibuat ulang sebelum menghapus.",
  ],
  Caution: [
    "Hati-hati",
    TriangleAlert,
    "Mungkin berisi data pribadi atau data aplikasi. Pastikan ada cadangan dan periksa isinya.",
  ],
  Protected: [
    "Dilindungi",
    ShieldX,
    "Komponen sistem atau lokasi sensitif. Penghapusan langsung melalui SpyDrive diblokir.",
  ],
  Unknown: [
    "Belum dikenal",
    ShieldQuestion,
    "Aturan lokal belum mengenali item ini. Periksa pemilik dan fungsinya sebelum menghapus.",
  ],
} as const;
export function reason(r: Row) {
  if (r.safety === "Conditional")
    switch (r.name.toLowerCase()) {
      case "node_modules":
        return "Dependensi Node.js. Pastikan paket dapat diinstal ulang dan tidak ada perubahan lokal di dalamnya.";
      case "target":
        return "Folder build di samping Cargo.toml. Periksa isinya dan gunakan cargo clean jika sesuai.";
      case "temp":
        return "File sementara mungkin masih digunakan. Jangan hapus seluruh folder Temp.";
    }
  return badges[r.safety][2];
}
export function Badge({
  row,
  click,
  google,
}: {
  row: Row;
  click: () => void;
  google: () => void;
}) {
  const [label, Icon] = badges[row.safety];
  return (
    <div
      className="flex items-center gap-1"
      onDoubleClick={(e) => e.stopPropagation()}
    >
      <button
        title={t(reason(row))}
        onClick={click}
        className={"badge " + row.safety}
      >
        <Icon size={14} />
        {t(label)}
      </button>
      {row.safety === "Unknown" && (
        <button
          title={t("Cari nama di Google")}
          className="mini"
          onClick={google}
        >
          <Search size={14} />
        </button>
      )}
    </div>
  );
}
export const num = (n: number) => n.toLocaleString(locale());
export function size(bytes: number) {
  const i = Math.max(0, Math.min(5, Math.floor(Math.log2(bytes || 1) / 10)));
  return (
    (bytes / 1024 ** i).toLocaleString(locale(), {
      maximumFractionDigits: i ? 1 : 0,
    }) +
    " " +
    ["B", "KiB", "MiB", "GiB", "TiB", "PiB"][i]
  );
}
export const colors = [
  "#539aff",
  "#a18aff",
  "#37cabb",
  "#f4b65b",
  "#f383a7",
  "#78d4f7",
];
export function Artwork() {
  return (
    <svg viewBox="0 0 320 180" className="art" aria-hidden>
      <defs>
        <linearGradient id="lid" x2=".85" y2="1">
          <stop stopColor="#a8dbff" />
          <stop offset=".44" stopColor="#5da6ff" />
          <stop offset="1" stopColor="#2860e9" />
        </linearGradient>
        <linearGradient id="edge">
          <stop stopColor="#2550c8" />
          <stop offset=".46" stopColor="#3777ff" />
          <stop offset=".5" stopColor="#214bcc" />
          <stop offset="1" stopColor="#112971" />
        </linearGradient>
        <pattern id="grid" width="72" height="36" patternUnits="userSpaceOnUse">
          <path
            d="M0 18 36 0 72 18 36 36Z"
            fill="none"
            stroke="#539aff"
            opacity=".22"
          />
        </pattern>
      </defs>
      <rect width="320" height="180" fill="url(#grid)" />
      {[72, 40, 8].map((y, i) => (
        <g key={y} transform={"translate(73 " + y + ")"}>
          <path
            d="M0 42 V58 Q0 64 8 68 L80 104 Q87 108 94 104 L166 68 Q174 64 174 58 V42Z"
            stroke="#488afc"
            fill="url(#edge)"
          />
          <path
            d="M5 36 79 1 Q87 -3 95 1 L169 36 Q179 42 169 48 L95 84 Q87 88 79 84 L5 48 Q-5 42 5 36"
            fill={i === 2 ? "url(#lid)" : "#1b439e"}
            stroke="#96ccff"
          />
          <path
            d="M13 60 50 78"
            stroke="#132d86"
            strokeWidth="5"
            strokeLinecap="round"
          />
          <path
            d="M147 69 159 63"
            stroke="#62f8ff"
            strokeWidth="4"
            strokeLinecap="round"
          />
        </g>
      ))}
      <g
        fill="none"
        stroke="#daefff"
        strokeWidth="3"
        transform="translate(160 50) scale(1 .5)"
      >
        <circle r="32" />
        <circle r="13" />
        <path d="M-23 0A23 23 0 0 1 0 -23M23 0A23 23 0 0 1 0 23" />
      </g>
    </svg>
  );
}
