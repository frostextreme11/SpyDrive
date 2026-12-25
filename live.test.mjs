// Run against the production bundle with a deterministic, offline Tauri bridge.
import { JSDOM } from "jsdom";
import { readdirSync, unlinkSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";
import test from "node:test";

// jsdom has no layout engine. Optionally measure the rendered cards in Chromium.
function checkGallery(markup) {
  const css = readdirSync("dist/assets").find((n) => n.endsWith(".css"));
  const fixture = ".gallery-" + process.pid + ".tmp.html";
  const html = `<!doctype html><meta charset="utf-8">
    <link rel="stylesheet" href="dist/assets/${css}">
    <div class="explorer" style="height:480px">${markup}</div>
    <output></output><script>
    const grid = document.querySelector(".gallery");
    const samples = Array.from(grid.querySelectorAll(".item"));
    for(let i=samples.length;i<120;i++) grid.append(samples[i%samples.length].cloneNode(true));
    for(const width of [670, 1000, 1610, 795]){
      grid.style.width=width+"px";
      const rects=Array.from(grid.querySelectorAll(".item"), item=>item.getBoundingClientRect());
      const columns=rects.findIndex(r=>r.top!==rects[0].top);
      const gap=parseFloat(getComputedStyle(grid).rowGap);
      if(columns<1 || gap<=0 || grid.scrollHeight<=grid.clientHeight) throw Error("Missing rows");
      for(const [i,r] of rects.entries()){
        if(Math.abs(r.width-r.height)>1) throw Error("Not square");
        if(i>=columns && Math.abs(r.top-rects[i-columns].bottom-gap)>1) throw Error("Row spacing");
      }
    }
    grid.remove();
    document.querySelector("output").textContent="passed";
    </script>`;
  writeFileSync(fixture, html, { flag: "wx" });
  try {
    const result = execFileSync(
      process.env.CHROME_PATH,
      [
        "--headless=new",
        "--disable-background-networking",
        "--no-first-run",
        "--dump-dom",
        pathToFileURL(fixture).href,
      ],
      { encoding: "utf8", windowsHide: true, timeout: 30000 },
    );
    assert.ok(
      result.includes("<output>passed</output>"),
      "Square cards must not overlap adjacent rows",
    );
  } finally {
    unlinkSync(fixture);
  }
}

test("browse and exclude during scan, navigate, localize, delete without rescan, and cancel", async () => {
  const dom = new JSDOM('<div id="root"></div>', {
    url: "http://tauri.localhost/",
  });
  const { window } = dom;
  let thumbCalls = 0,
    activeThumbs = 0,
    peakThumbs = 0;
  globalThis.IntersectionObserver = class {
    constructor(fn) {
      this.fn = fn;
    }
    observe() {
      this.fn([{ isIntersecting: true }]);
    }
    disconnect() {}
  };
  for (const key of [
    "window",
    "document",
    "localStorage",
    "MutationObserver",
    "innerWidth",
    "innerHeight",
    "Element",
    "HTMLInputElement",
    "HTMLSelectElement",
    "HTMLButtonElement",
  ])
    globalThis[key] = window[key];
  const first = "C:\\",
    other = "D:\\";
  let token,
    deleted = false;
  const requests = [];
  const batches = [];
  let resolveBatch;
  let finish,
    cancel,
    starts = 0,
    phase = 0,
    paused = false,
    reads = 0;
  window.__TAURI_INTERNALS__ = {
    invoke: async (command, args) => {
      switch (command) {
        case "saved_scans":
          return [{ root: first, time: 1700000000000, bytes: 512 }];
        case "restore_scan":
          return {
            root: first,
            time: 1700000000000,
            bytes: 512,
            files: 1,
            folders: 1,
            ms: 8,
            skipped: 0,
            generation: 8,
            cached: true,
            saved: true,
            report: {
              comparedAt: 1600000000000,
              previousBytes: 12,
              reused: 1,
              incomplete: false,
              changes: [
                {
                  path: first + "Project",
                  before: 12,
                  after: 512,
                  exists: true,
                },
                { path: first + "Gone", before: 10, after: 0, exists: false },
              ],
            },
          };
        case "resolve_folder":
          return args.input;
        case "delete_items":
          assert.equal(args.english, true);
          batches.push(args);
          if (args.permanent)
            return new Promise((resolve) => {
              resolveBatch = resolve;
            });
          deleted = true;
          return {
            totals: { files: 0, folders: 1, bytes: 0 },
            removed: args.items.map((r) => r.expected),
            failed: [],
          };
        case "thumbnail": {
          thumbCalls++;
          activeThumbs++;
          peakThumbs = Math.max(peakThumbs, activeThumbs);
          await delay(12);
          activeThumbs--;
          return args.expected.endsWith("broken.mp4")
            ? null
            : "data:image/png;base64,iVBORw0KGgo=";
        }
        case "drives":
          return [first, other].map((path) => ({
            path,
            label: "Disk",
            total: 500,
            free: 200,
          }));
        case "ignore_folders":
          assert.equal(args.token, token);
          requests.push(args.paths);
          return;
        case "start":
          token = args.token;
          starts++;
          return new Promise((resolve, reject) => {
            finish = () =>
              resolve({
                root: first,
                ignored: requests.flat(),
                files: 1,
                folders: 1,
                bytes: 512,
                ms: 890,
                skipped: 0,
                generation: 1,
                top: [],
              });
            cancel = () => reject("Dibatalkan");
          });
        case "progress":
          return { bytes: 256, count: 1, elapsed: 1, folder: first };
        case "control":
          paused = args.state === 1;
          if (args.state === 2) cancel();
          return;
        case "page": {
          reads++;
          const location = args.location;
          const isRoot = location === first;
          if (args.query.view === "large")
            return {
              total: 4,
              crumbs: [[first, first]],
              max: 2048,
              skipped: 0,
              rows: ["photo.jpg", "movie.mp4", "broken.mp4", "other.png"].map(
                (name, i) => ({
                  id: 10 + i,
                  name,
                  path: first + name,
                  size: 512,
                  dir: false,
                  modified: 1,
                  started: true,
                  done: true,
                  files: 1,
                  safety: "Caution",
                  partial: false,
                  parent: 0,
                }),
              ),
            };
          if (deleted && !isRoot && args.generation === 1)
            return {
              rows: [],
              total: 0,
              crumbs: [
                [first, first],
                [location, "Project"],
              ],
              max: 0,
              skipped: 0,
            };
          const name = isRoot
            ? "Project"
            : location === other
              ? "elsewhere.txt"
              : "hello.txt";
          const row = {
            name,
            path: location + (location.endsWith("\\") ? "" : "\\") + name,
            dir: isRoot,
            size: phase === 0 ? 0 : phase === 1 ? 256 : 512,
            files: 1,
            partial: false,
            started: !isRoot || phase > 0,
            done: !isRoot || phase === 2,
            id: 1,
            parent: 0,
            safety: "Unknown",
            modified: 0,
          };
          const extra = args.generation === 1 ? ["Photos", "Videos"] : [];
          return {
            rows: isRoot
              ? [
                  row,
                  ...["Windows", "Build", "Cache", ...extra].map((name, i) => ({
                    ...row,
                    id: i + 2,
                    path: first + name,
                    name,
                    safety: i === 0 ? "Protected" : "Unknown",
                  })),
                ]
              : [row],
            total: isRoot ? 4 + extra.length : 1,
            crumbs: [[location, location]],
            max: 512,
            skipped: 0,
          };
        }
        default:
          throw Error(command);
      }
    },
  };
  const find = (label) =>
    [...document.querySelectorAll("button")].find(
      (b) => b.textContent.trim() === label,
    );
  async function until(fn) {
    for (let i = 0; i < 120; i++) {
      if (fn()) return;
      await delay(20);
    }
    assert.fail(document.body.textContent);
  }
  const has = (text) => document.body.textContent.includes(text);
  const openFolder = () =>
    document
      .querySelector(".item")
      .dispatchEvent(new window.MouseEvent("dblclick", { bubbles: true }));
  try {
    if (process.env.CHROME_PATH) localStorage.fileView = "grid";
    await import(
      "./dist/assets/" +
        readdirSync("dist/assets").find((n) => n.endsWith(".js"))
    );
    await until(() => find("Pindai drive"));
    await until(() => find("Buka indeks"));
    find("Buka indeks").click();
    await until(
      () =>
        find("Perbarui indeks") && has("Perbarui indeks sebelum menghapus."),
    );
    assert.equal(starts, 0);
    await until(() => document.querySelector(".item"));
    document.querySelector(".item").dispatchEvent(
      new window.MouseEvent("contextmenu", {
        bubbles: true,
        clientX: 45,
        clientY: 80,
      }),
    );
    await until(() => find("Pindai folder ini saja"));
    assert.ok(
      [...document.querySelectorAll(".menu button")].some(
        (b) => b.textContent.includes("Recycle Bin") && b.disabled,
      ),
    );
    window.dispatchEvent(
      new window.KeyboardEvent("keydown", { key: "Escape" }),
    );
    await until(() => !document.querySelector(".menu"));
    find("Pertumbuhan").click();
    await until(() => has("+500 B") && has("Gone"));
    find("Bertambah").click();
    await until(() => !has("Gone"));
    document.querySelector(".growth-row").click();
    await until(() => find("Perbarui indeks"));
    find("Ganti drive").click();
    await until(() => find("Pindai drive"));
    find("Pindai drive").click();
    await until(() => has("Menunggu") && find("Jeda"));
    if (process.env.CHROME_PATH) {
      checkGallery(document.querySelector(".gallery").outerHTML);
      document.querySelector('[aria-label="Daftar"]').click();
      await until(() => !document.querySelector(".gallery"));
    }
    phase = 1;
    await until(() =>
      document.querySelector(".item")?.textContent.includes("≥ 256 B"),
    );
    const rightClick = (name) =>
      Array.from(document.querySelectorAll(".item"))
        .find((e) => e.textContent.includes(name))
        .dispatchEvent(
          new window.MouseEvent("contextmenu", {
            bubbles: true,
            clientX: 100,
            clientY: 120,
          }),
        );
    rightClick("Windows");
    await until(() => find("Abaikan untuk scan ini"));
    find("Abaikan untuk scan ini").click();
    await until(() => has("1 diabaikan"));
    assert.deepEqual(requests[0], [first + "Windows"]);
    find("Jeda").click();
    await until(() => paused);
    for (const name of ["Build", "Cache"])
      document
        .querySelector('input[aria-label="Pilih ' + name + ' untuk diabaikan"]')
        .click();
    await until(() => find("Abaikan 2 folder"));
    rightClick("Cache");
    await until(() => find("Abaikan 2 folder untuk scan ini"));
    find("Abaikan 2 folder untuk scan ini").click();
    await until(() => has("3 diabaikan"));
    assert.deepEqual(requests[1], [first + "Build", first + "Cache"]);
    assert.equal(document.querySelectorAll(".item .excluded").length, 3);
    openFolder();
    await until(() => has("hello.txt"));
    find("Disk (D:)").click();
    await until(() => has("elsewhere.txt"));
    assert.equal(starts, 1);
    find("Lanjut").click();
    await until(() => !paused);
    find("Lihat").click();
    phase = 2;
    await until(() =>
      document.querySelector(".item")?.textContent.includes("512 B"),
    );
    openFolder();
    await until(() => has("hello.txt"));
    finish();
    await until(
      () => !find("Jeda") && has("hello.txt") && find("Pindai ulang"),
    );
    const count = reads;
    await delay(530);
    assert.equal(reads, count);
    const press = (key, extra = {}, target = window) =>
      target.dispatchEvent(
        new window.KeyboardEvent("keydown", {
          key,
          bubbles: true,
          cancelable: true,
          ...extra,
        }),
      );
    document.querySelector(".address-bar").click();
    await until(() => document.querySelector(".address"));
    const address = document.querySelector(".address");
    assert.equal(address.value, first + "Project");
    assert.equal(address.selectionStart, 0);
    assert.equal(address.selectionEnd, address.value.length);
    press("Backspace", {}, address);
    await delay(30);
    assert.ok(document.querySelector(".address"));
    press("Escape", {}, address);
    await until(() => document.querySelector(".address-bar"));
    press("Backspace");
    await until(() => has("Project") && !has("hello.txt"));
    press("l", { ctrlKey: true });
    await until(() => document.querySelector(".address"));
    const edit = document.querySelector(".address");
    Object.getOwnPropertyDescriptor(
      window.HTMLInputElement.prototype,
      "value",
    ).set.call(edit, first + "Project");
    edit.dispatchEvent(new window.Event("input", { bubbles: true }));
    await delay(20);
    press("Enter", {}, edit);
    await until(
      () => has("hello.txt") && document.querySelector(".address-bar"),
    );
    const prefs = () => document.querySelector(".open-settings").click();
    const change = (sel, value) => {
      const el = document.querySelector(sel);
      el.value = value;
      el.dispatchEvent(new window.Event("change", { bubbles: true }));
    };
    prefs();
    await until(() => document.querySelector(".prefs"));
    change(".prefs select", "en");
    await until(() => has("Mouse buttons"));
    change('select[aria-label="Mouse 4"]', "up");
    await until(() => JSON.parse(localStorage.bindings).mouse3 === "up");
    assert.equal(localStorage.language, "en");
    document.querySelector('[data-command="view"] .assign').click();
    await until(() => document.querySelector(".recording"));
    press("f", { ctrlKey: true });
    await until(() => has("Already assigned"));
    press("h", { ctrlKey: true });
    await until(() => !document.querySelector(".recording"));
    assert.equal(JSON.parse(localStorage.bindings)["Ctrl+KeyH"], "view");
    assert.equal(JSON.parse(localStorage.bindings)["Ctrl+KeyG"], "off");
    document.querySelector('[data-command="back"] .add-key').click();
    await until(() => document.querySelector(".recording"));
    press("F8");
    await until(() => !document.querySelector(".recording"));
    assert.equal(JSON.parse(localStorage.bindings).F8, "back");
    press("Escape");
    await until(() => !document.querySelector(".prefs"));
    assert.ok(find("Rescan"));
    press("g", { ctrlKey: true });
    await delay(30);
    assert.equal(document.querySelector(".gallery"), null);
    press("h", { ctrlKey: true });
    await until(() =>
      document
        .querySelector(".gallery .file-size")
        ?.textContent.includes("512 B"),
    );
    assert.equal(localStorage.fileView, "grid");
    assert.equal(thumbCalls, 0);
    find("Large files").click();
    await until(() => document.querySelectorAll(".gallery img").length === 3);
    assert.equal(document.querySelectorAll(".gallery .file-size").length, 4);
    if (process.env.CHROME_PATH)
      checkGallery(document.querySelector(".gallery").outerHTML);
    assert.equal(thumbCalls, 4);
    assert.equal(peakThumbs, 2);
    assert.ok(
      document
        .querySelector(".gallery .filename")
        ?.textContent.includes(first + "photo.jpg"),
    );
    document.querySelector('[aria-label="List"]').click();
    await until(() => !document.querySelector(".gallery"));
    document.querySelector('[aria-label="Thumbnail"]').click();
    await until(() => document.querySelectorAll(".gallery img").length === 3);
    assert.equal(thumbCalls, 5);
    const clickRow = async (i, options = {}) => {
      const row = document.querySelectorAll(".item")[i];
      row.dispatchEvent(
        new window.MouseEvent("mousedown", {
          bubbles: true,
          cancelable: true,
          ...options,
        }),
      );
      row.dispatchEvent(
        new window.MouseEvent("click", { bubbles: true, ...options }),
      );
      await delay(25);
    };
    await clickRow(0);
    await clickRow(2, { ctrlKey: true });
    assert.equal(document.querySelectorAll(".item.selected").length, 2);
    rightClick("photo.jpg");
    await until(
      () => has("Permanently delete (2)") || has("Delete permanently (2)"),
    );
    press("Escape");
    await delay(25);
    press("Delete", { shiftKey: true });
    await until(() => batches.length === 1 && has("Deleting"));
    assert.deepEqual(
      batches[0].items.map((r) => r.expected),
      [first + "photo.jpg", first + "broken.mp4"],
    );
    assert.ok(!document.querySelector("main").hasAttribute("inert"));
    assert.ok(!document.querySelector("nav").hasAttribute("inert"));
    find("Explorer").click();
    await until(() => has("Project"));
    openFolder();
    await until(() => has("hello.txt"));
    await clickRow(0);
    press("Delete", { shiftKey: true });
    press("F5");
    await delay(30);
    assert.equal(starts, 1);
    assert.equal(batches.length, 1);
    press("F8");
    await until(() => has("Project") && !has("hello.txt"));
    find("Disk (D:)").click();
    await until(() => has("elsewhere.txt") && has("Deleting"));
    find("Disk (C:)").click();
    await until(() => has("Project") && !has("elsewhere.txt"));
    await clickRow(0);
    resolveBatch({
      totals: { files: 1, folders: 1, bytes: 512 },
      removed: [first + "photo.jpg"],
      failed: [first + "broken.mp4"],
    });
    await until(() => !has("Deleting") && has("not deleted") && has("Project"));
    await until(() =>
      document.querySelector(".item.selected")?.textContent.includes("Project"),
    );
    press("a", { ctrlKey: true });
    await until(() => document.querySelectorAll(".item.selected").length === 6);
    press("Delete", { shiftKey: true });
    await delay(30);
    assert.equal(batches.length, 1);
    await clickRow(4);
    await clickRow(5, { shiftKey: true });
    await until(() => document.querySelectorAll(".item.selected").length === 2);
    press("Delete", { shiftKey: true });
    await until(() => batches.length === 2);
    assert.deepEqual(
      batches[1].items.map((r) => r.expected),
      [first + "Photos", first + "Videos"],
    );
    resolveBatch(null);
    await until(() => !has("Deleting"));
    press("Escape");
    await until(() => !document.querySelector(".item.selected"));
    find("Explorer").click();
    await until(() => document.querySelector(".gallery") && has("Project"));
    openFolder();
    await until(() => has("hello.txt"));
    press("F8");
    await until(() => !has("hello.txt") && has("Project"));
    openFolder();
    await until(() => has("hello.txt"));
    prefs();
    await until(() => document.querySelector(".prefs"));
    document.querySelector(".reset-keys").click();
    await until(
      () => JSON.parse(localStorage.bindings)["Ctrl+KeyG"] === "view",
    );
    assert.equal(JSON.parse(localStorage.bindings).mouse3, "up");
    press("Escape");
    await until(() => !document.querySelector(".prefs"));
    press("g", { ctrlKey: true });
    await until(() => !document.querySelector(".gallery"));
    window.dispatchEvent(
      new window.MouseEvent("mousedown", { button: 3, bubbles: true }),
    );
    await until(() => has("Project") && !has("hello.txt"));
    openFolder();
    await until(() => has("hello.txt"));
    document.querySelector(".item").click();
    await delay(40);
    press("Delete");
    await until(() => deleted && has("No matching items"));
    assert.equal(starts, 1);
    assert.equal(batches.at(-1).permanent, false);
    assert.ok(document.querySelector(".address-bar").title.includes("Project"));
    prefs();
    await until(() => document.querySelector(".prefs"));
    change(".prefs select", "id");
    await until(() => has("Tombol mouse"));
    press("Escape");
    await until(() => !document.querySelector(".prefs"));
    find("Pindai ulang").click();
    await until(
      () =>
        find("Batalkan") &&
        document.querySelectorAll(".mark-folder").length === 4,
    );
    assert.equal(document.querySelectorAll(".item .excluded").length, 0);
    find("Batalkan").click();
    await until(() => !find("Batalkan") && has("Project"));
    assert.equal(JSON.parse(localStorage.historyLog).length, 1);
  } finally {
    dom.window.close();
  }
});
