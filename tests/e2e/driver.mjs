// A small WebDriver client for the real, built app (through tauri-driver).
import { spawn, execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const windows = process.platform === "win32";
export const APP = resolve(process.env.MUSE_E2E_APP ?? `target/release/muse-ai${windows ? ".exe" : ""}`);
const PORT = +(process.env.MUSE_E2E_PORT ?? 4444);

/** Start the app with an empty home folder, or with `home` to continue an earlier one. */
export async function launch({ home, bin, size = [1280, 820] } = {}) {
  home ??= mkdtempSync(join(tmpdir(), "muse-e2e-"));
  const env = { ...process.env, HOME: home, XDG_DATA_HOME: join(home, ".local/share"), PATH: bin ? `${bin}:${process.env.PATH}` : process.env.PATH };
  const d = spawn("tauri-driver", ["--port", String(PORT), "--native-port", String(PORT + 1)], { env, stdio: ["ignore", "inherit", "inherit"] });
  const call = async (method, path, body) => {
    const r = await fetch(`http://127.0.0.1:${PORT}${path}`, { method, body: body && JSON.stringify(body), headers: { "content-type": "application/json" } });
    const j = await r.json();
    if (!r.ok) throw new Error(j.value?.message || j.value?.error || r.statusText);
    return j.value;
  };
  for (let i = 0; ; i++) {
    try { await call("GET", "/status"); break; } catch (e) { if (i > 50) throw e; await sleep(100); }
  }
  const { sessionId } = await call("POST", "/session", { capabilities: { alwaysMatch: { "tauri:options": { application: APP } } } });
  const s = `/session/${sessionId}`;
  await call("POST", `${s}/window/rect`, { width: size[0], height: size[1] }).catch(() => {});
  const js = (code, ...args) => call("POST", `${s}/execute/sync`, { script: code, args });
  const KEY = "element-6066-11e4-a52e-4f735466cecf";

  /** Finds visible elements by accessible name or text, the way a person would. */
  const FIND = `
    const [name, within, tags] = arguments; const seen = (e) => e.checkVisibility?.() ?? !!e.offsetParent;
    const roots = [...document.querySelectorAll(within || 'body')].filter(seen); const root = roots.at(-1); if (!root) return null;
    const label = (e) => (e.getAttribute('aria-label') || (e.labels && [...e.labels].map((l) => l.textContent).join(' ')) || e.textContent || '').trim();
    const all = [...root.querySelectorAll(tags || 'button,input,textarea,select,[role=option],a')].filter((e) => seen(e) && !e.disabled);
    return all.find((e) => label(e) === name) || all.find((e) => label(e).startsWith(name)) || null;`;
  const app = {
    home, js,
    async until(what, fn, ms = 15000) {
      const end = Date.now() + ms;
      let last;
      do { try { const v = await fn(); if (v) return v; } catch (e) { last = e; } await sleep(80); } while (Date.now() < end);
      throw new Error(`Timed out waiting for ${what}${last ? ` (${last.message})` : ""}`);
    },
    find: (name, within, ms) => app.until(`"${name}"`, () => js(FIND, name, within), ms),
    async click(name, within, ms) { await app.until(`a click on "${name}"`, async () => { const e = await js(FIND, name, within); if (e) await call("POST", `${s}/element/${e[KEY]}/click`, {}); return !!e; }, ms); },
    async type(name, text, within) { const e = await app.find(name, within); await call("POST", `${s}/element/${e[KEY]}/clear`, {}).catch(() => {}); await call("POST", `${s}/element/${e[KEY]}/value`, { text }); },
    text: (sel = "body") => js(`return [...document.querySelectorAll(arguments[0])].map((e) => e.innerText).join('\\n')`, sel),
    see: (t, ms, sel) => app.until(`text "${t}"`, async () => (t instanceof RegExp ? t.test(await app.text(sel)) : (await app.text(sel)).includes(t)), ms),
    go: (page) => app.click(page, "nav"),
    async shot(name) { await sleep(350); mkdirSync("tests/e2e/shots", { recursive: true }); writeFileSync(`tests/e2e/shots/${name}.png`, Buffer.from(await call("GET", `${s}/screenshot`), "base64")); },
    /** Closes the window as a user does, then waits for the process to end. */
    async quit() {
      await js(`document.querySelector('[aria-label="Close"]').click()`).catch(() => {});
      await app.until("the app to exit", () => !running(), 10000);
      await call("DELETE", s).catch(() => {});
      d.kill();
      await sleep(300);
    },
    kill() { d.kill(); },
  };
  await app.until("the first screen", () => js(`return document.querySelectorAll('button').length > 3`), 30000);
  return app;
}
function running() {
  try { return execFileSync("pgrep", ["-f", `^${APP}`]).length > 0; } catch { return false; }
}
