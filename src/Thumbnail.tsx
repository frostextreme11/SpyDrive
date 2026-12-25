import { useEffect, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Play } from "lucide-react";
import type { Row } from "./lib";

const video = /\.(mp4|mov|m4v|avi|mkv|webm|wmv|mpeg|mpg|3gp|mts|m2ts)$/i;
const image =
  /\.(jpe?g|jfif|png|gif|webp|bmp|tiff?|heic|heif|avif|dng|cr2|nef|arw)$/i;
const cache = new Map<string, string>();
const queue = new Set<() => Promise<void>>();
let active = 0;
function drain() {
  while (active < 2 && queue.size) {
    const task = queue.values().next().value!;
    queue.delete(task);
    active++;
    void task().finally(() => {
      active--;
      drain();
    });
  }
}

export function Thumbnail({
  row,
  generation,
  children,
}: {
  row: Row;
  generation: number;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const { dir, path, name, id, size, modified } = row;
  const isVideo = !dir && video.test(name);
  const eligible = isVideo || (!dir && image.test(name));
  const key = JSON.stringify([path, size, modified, generation]);
  const [src, setSrc] = useState<string>();
  useEffect(() => {
    if (!eligible || !ref.current) return;
    let visible = false,
      running = false,
      disposed = false,
      failed = false;
    async function request() {
      if (disposed || !visible || failed || running) return;
      running = true;
      try {
        const url =
          cache.get(key) ??
          (await invoke<string | null>("thumbnail", {
            generation,
            id,
            expected: path,
          }));
        if (!url) {
          failed = true;
          return;
        }
        cache.delete(key);
        cache.set(key, url);
        if (cache.size > 72) cache.delete(cache.keys().next().value!);
        if (!disposed && visible) setSrc(url);
      } catch {
        failed = true;
      } finally {
        running = false;
      }
    }
    const observer = new IntersectionObserver(
      ([entry]) => {
        visible = entry.isIntersecting;
        if (visible) {
          queue.add(request);
          drain();
        } else {
          queue.delete(request);
          setSrc(undefined);
        }
      },
      { root: ref.current.closest(".table"), rootMargin: "100px" },
    );
    observer.observe(ref.current);
    return () => {
      disposed = true;
      queue.delete(request);
      observer.disconnect();
    };
  }, [eligible, key, id, generation, path]);
  return (
    <>
      <div className="thumb-face" ref={ref}>
        {src ? (
          <img
            src={src}
            alt=""
            draggable={false}
            decoding="async"
            onError={() => setSrc(undefined)}
          />
        ) : (
          children
        )}
      </div>
      {!dir && name.includes(".") && (
        <span className="format-tag">
          {isVideo && <Play size={11} fill="currentColor" />}
          {name.split(".").at(-1)?.slice(0, 9).toUpperCase()}
        </span>
      )}
    </>
  );
}
