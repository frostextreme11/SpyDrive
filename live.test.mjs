// Run against the production bundle with a deterministic, offline Tauri bridge.
import { JSDOM } from "jsdom";
import { readdirSync } from "node:fs";
import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";
import test from "node:test";
test("browse and exclude during scan, navigate, localize, delete without rescan, and cancel", async () => {
  const dom = new JSDOM('<div id="root"></div>', {
    url: "http://tauri.localhost/",
  });
  const { window } = dom;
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
  let finish,
    cancel,
    starts = 0,
    phase = 0,
    paused = false,
    reads = 0;
  window.__TAURI_INTERNALS__ = {
    invoke: async (command, args) => {
      switch (command) {
        case "resolve_folder":
          return args.input;
        case "action":
          assert.equal(args.kind, "trash");
          assert.equal(args.english, true);
          deleted = true;
          return { files: 0, folders: 1, bytes: 0 };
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
          return {
            rows: isRoot
              ? [
                  row,
                  ...["Windows", "Build", "Cache"].map((name, i) => ({
                    ...row,
                    id: i + 2,
                    path: first + name,
                    name,
                    safety: i === 0 ? "Protected" : "Unknown",
                  })),
                ]
              : [row],
            total: isRoot ? 4 : 1,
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
    await import(
      "./dist/assets/" +
        readdirSync("dist/assets").find((n) => n.endsWith(".js"))
    );
    await until(() => find("Pindai drive"));
    find("Pindai drive").click();
    await until(() => has("Menunggu") && find("Jeda"));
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
    press("Escape");
    await until(() => !document.querySelector(".prefs"));
    assert.ok(find("Rescan"));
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
