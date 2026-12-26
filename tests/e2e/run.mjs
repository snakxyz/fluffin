// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { launch, sleep } from "./driver.mjs";

const { MUSE_E2E_GGUF: gguf, MUSE_E2E_BIN: bin } = process.env;
const online = !!process.env.MUSE_E2E_ONLINE;
const registry = online && process.env.MUSE_E2E_ONLINE !== "github";
let a = await launch({ bin: bin && resolve(bin) });
let failed = 0;
async function step(name, fn) {
  if (process.env.MUSE_E2E_ONLY && !new RegExp(process.env.MUSE_E2E_ONLY).test(name)) return;
  if (failed && !process.env.MUSE_E2E_KEEP_GOING) return console.log(`skip  ${name}`);
  const t = Date.now();
  try { await fn(); console.log(`ok    ${name} (${Date.now() - t} ms)`); } catch (e) {
    failed++;
    console.log(`FAIL  ${name}: ${e.message}`);
    await a.shot(`fail-${failed}`).catch(() => {});
    await a.js(`document.querySelectorAll('[role=dialog] [aria-label=Close]').forEach((b)=>b.click())`).catch(() => {});
    await sleep(500);
  }
}

await step("first run scans real hardware", async () => {
  await a.see("Your own AI, on this computer");
  await a.click("Set up this computer");
  await a.see("Detecting processor");
  await a.shot("01-scan");
  await a.see("This computer is ready", 30000);
  const cpu = /model name\s*:\s*(.+)/.exec(execFileSync("cat", ["/proc/cpuinfo"], { encoding: "utf8" }))?.[1].trim();
  if (cpu) await a.see(cpu.replace(/\s+/g, " "));
  await a.shot("02-ready");
  await a.click("Open Fluffin");
  await a.see("Welcome to Fluffin.");
  await sleep(1500);
  await a.shot("03-home");
});
await step("hardware report opens", async () => {
  await a.click("Full report");
  await a.see("Physical cores");
  await a.shot("04-report");
  await a.click("Close", "[role=dialog]");
});
await step("every page opens", async () => {
  for (const [p, t, n] of [["Models", "Memory it takes here", "05-explore"], ["Create", "Pick a model to begin", "05-create"], ["Installed", "Programs that run models", "06-models"], ["Performance", "Writing speed", "07-performance"], ["Benchmarks", "Run a benchmark", "08-benchmarks"], ["Settings", "Theme", "09-settings"]]) {
    await a.go(p);
    await a.see(t);
    await a.shot(n);
  }
});
await step("settings change the app", async () => {
  await a.click("Light");
  await a.until("light theme", () => a.js(`return document.documentElement.dataset.theme==='light'`));
  await a.shot("10-light");
  assert.equal(await a.js(`return document.querySelector('[role=switch][aria-label="Simple mode"]').getAttribute('aria-checked')`), "true");
  await a.click("Simple mode");
  await a.click("Performance", "[role=tablist]");
  await a.type("Processor threads", "3\n");
  await a.see("Default context");
  await a.shot("11-settings-performance");
  await a.click("Privacy", "[role=tablist]");
  await a.see("What Fluffin may connect to");
  await a.shot("12-privacy");
  await a.click("Application", "[role=tablist]");
  await a.click("Show recent");
  await a.see("started");
  await a.click("Appearance", "[role=tablist]");
  await a.click("Dark");
});

if (process.env.MUSE_E2E_VOICE) {
  await step("the companion speaks with the real voice", async () => {
    const db = execFileSync("find", [a.home, "-name", "muse.db"], { encoding: "utf8" }).trim();
    symlinkSync(resolve(process.env.MUSE_E2E_VOICE), db.replace(/muse\.db$/, "voice"));
    await a.js(`window.before=true;location.reload()`);
    await a.until("the welcome to end", () => a.js(`return !window.before&&!!document.querySelector('nav')&&!document.querySelector('.intro')`));
    await a.go("Settings");
    await a.click("Pombo", "[role=tablist]");
    await a.find("Listen", undefined, 10000);
    await a.until("the page to settle", () => a.js(`return document.getAnimations().every(x=>x.playState!=='running'||x.effect.getComputedTiming().endTime===Infinity)`));
    await a.click("Listen");
    await a.until("the voice to start", () => a.js(`return [...document.querySelectorAll('button')].some(b=>b.innerText==='Stop')`), 5000);
    const t = Date.now();
    await a.until("the end of the sentence", () => a.js(`return [...document.querySelectorAll('button')].some(b=>b.innerText==='Listen')`), 40000);
    assert.ok(Date.now() - t > 3500, "it was heard, not skipped");
    assert.equal(await a.js(`return document.querySelectorAll('[role=alert]').length`), 0);
    await a.shot("13-companion");
  });
}
if (gguf) {
  await step("imports a GGUF file through the system dialog", async () => {
    await a.go("Installed");
    await a.click("Import a GGUF file");
    const win = await a.until("the file dialog", () => execFileSync("xdotool", ["search", "--onlyvisible", "--name", "Import a model"], { encoding: "utf8" }).trim().split("\n").at(-1));
    await sleep(700);
    execFileSync("xdotool", ["windowfocus", win]);
    execFileSync("xdotool", ["key", "ctrl+l"]);
    execFileSync("xdotool", ["type", "--delay", "8", resolve(gguf)]);
    await sleep(500);
    execFileSync("import", ["-window", "root", "tests/e2e/shots/13-dialog.png"]);
    execFileSync("xdotool", ["key", "Return"]);
    await a.see("1 model,", 10000);
    await a.shot("13-imported");
  });
}
if (registry) {
  await step("finds the best model for a purpose, and downloads one after asking", async () => {
    await a.go("Home");
    await a.until("recommendations", () => a.js(`return document.querySelectorAll('[aria-label="Suggested models"] [role=tab]').length>=3`), 90000);
    await sleep(900);
    await a.shot("20-home-live");
    for (const [name, title] of [["Making pictures", "20-find-image"], ["Coding", "20-find-coding"]]) {
      await a.click("Find my best model");
      await a.see("What do you need a model for?");
      await a.js(`[...document.querySelectorAll('[role=dialog] button')].find(b=>b.innerText.startsWith(${JSON.stringify(name)})).click()`);
      await a.until("an answer", () => a.js(`const d=document.querySelector('[role=dialog]');return /^(Best for|Nothing fits)/.test(d?.innerText??'')`), 40000);
      await sleep(700);
      await a.shot(title);
      await a.click("Close", "[role=dialog]");
      await sleep(400);
    }
    await a.go("Models");
    await a.until("the models", () => a.js(`return document.querySelectorAll('main li h3').length>=20`), 30000);
    const makers = await a.js(`return [...new Set([...document.querySelectorAll('main li h3')].map(h=>h.textContent.trim().split(/[-_ ]/)[0].toLowerCase()))]`);
    assert.ok(makers.length >= 4, makers.join());
    await a.shot("21-explore-live");
    await a.type("Search the catalogue", "Muse-Glimmer-1.5-30B");
    await a.until("the search result", () => a.js(`const h=document.querySelector('main li h3 button');return /muse.glimmer/i.test(h?.innerText??'')`), 15000);
    await sleep(400);
    await a.js(`document.querySelector('main li h3 button').click()`);
    await a.until("its versions", () => a.js(`const b=document.querySelector('[role=radio]');b?.click();return !!b`), 30000);
    await sleep(700);
    await a.shot("22-detail-live");
    await a.js(`[...document.querySelectorAll('[role=dialog] button')].find(b=>b.innerText.startsWith('Download ')).click()`);
    await a.see("Estimated memory use");
    await sleep(500);
    await a.shot("23-confirm-live");
    await a.click("Download model");
    await a.see(/[\d.]+ [MG]B of 1\d\.\d GB/, 60000);
    await a.click("Pause");
    await a.see("Paused");
    await a.shot("24-paused");
    await a.click("Resume");
    await a.see(/Downloading|Waiting/);
    await a.click("Cancel download");
    await a.see("Cancelled");
    await a.js(`document.querySelector('.fixed.inset-0.z-30')?.click()`);
  });
}
if (online) {
  await step("adds a skill from GitHub after showing it", async () => {
    await a.go("Settings");
    await a.click("Extensions", "[role=tablist]");
    await a.type("GitHub address", "https://github.com/JuliusBrussee/caveman\uE007");
    await a.see("Nothing from this project was run", 30000);
    await a.shot("25-skill");
    await a.click("Add caveman");
    await a.see("Added");
    await a.click("Close", "[role=dialog]");
    await a.see("Your skills");
    await a.js(`document.querySelector('[role=switch][aria-label=caveman]').click()`);
    await a.click("Privacy", "[role=tablist]");
    await a.see("codeload.github.com", 10000);
    await a.shot("26-contacts");
  });
}
if (gguf) {
  await step("chats with real inference and streams", async () => {
    await a.go("Installed");
    await a.click("Chat", "main");
    await a.find("Message");
    await a.type("Message", "Name three primary colours.");
    await a.click("Send");
    await a.see(/Generating|Loading/, 20000);
    await a.see(/tokens\/s/, 60000);
    await a.shot("14-chat");
    await a.see("Ready");
  });
  await step("stops, edits and regenerates", async () => {
    await a.type("Message", "Write a very long story about the sea.");
    await a.click("Send");
    await a.until("some text", async () => (await a.js(`return [...document.querySelectorAll('article[aria-label=Reply]')].at(-1)?.querySelector('.md')?.innerText.length||0`)) > 5, 30000);
    await a.click("Stop");
    await a.see("stopped");
    await a.click("Regenerate");
    await a.click("Stop", undefined, 1500).catch(() => {});
    await a.until("idle", () => a.js(`return !document.querySelector('[aria-label="Stop"]')`));
    await a.click("Conversation settings");
    await a.type("Maximum reply length", "5\n");
    await a.click("Close settings");
    await a.click("Edit", "article[aria-label=You]");
    await a.type("Edit message", "Write a long story about the sea.");
    await a.click("Save and resend");
    await a.until("the edit", async () => (await a.js(`return [...document.querySelectorAll('article[aria-label=You]')].map(e=>e.innerText).join()`)).includes("Write a long story about the sea."));
    await a.until("the reply", () => a.js(`return !document.querySelector('[aria-label="Stop"]') && document.querySelectorAll('article').length===4`), 60000);
    await a.see("cut at the length limit");
  });
  await step("performance shows the measured reply", async () => {
    await a.go("Performance");
    await a.see("Time to first token");
    await a.see(/Average speed\s*[\d.]+ tokens\/s/);
    await sleep(3000);
    await a.shot("15-performance");
  });
  await step("benchmark asks, runs and is kept", async () => {
    await a.go("Benchmarks");
    await a.until("a model to pick", () => a.js(`const b=document.querySelector('[aria-label="Models to test"] button');b?.click();return !!b`));
    await a.click("Run benchmark");
    await a.click("Run benchmark", "[role=dialog]");
    await a.see("Comparison", 90000);
    await a.shot("16-benchmark");
  });
}
const { MUSE_E2E_TOOL_GGUF: tools, MUSE_E2E_FILES: files } = process.env;
if (tools && files) {
  await step("an extension reads and writes a real file, each time after asking", async () => {
    const dir = mkdtempSync(join(tmpdir(), "muse-notes-"));
    writeFileSync(join(dir, "shopping.txt"), "oat milk and 3 lemons");
    const conf = JSON.stringify({ mcpServers: { Notes: { command: "node", args: [resolve(files, "node_modules/@modelcontextprotocol/server-filesystem/dist/index.js"), dir] } } });
    await a.go("Installed");
    await a.click("Import a GGUF file");
    const win = await a.until("the file dialog", () => execFileSync("xdotool", ["search", "--onlyvisible", "--name", "Import a model"], { encoding: "utf8" }).trim().split("\n").at(-1));
    await sleep(700);
    execFileSync("xdotool", ["windowfocus", win]);
    execFileSync("xdotool", ["key", "ctrl+l"]);
    execFileSync("xdotool", ["type", "--delay", "8", resolve(tools)]);
    await sleep(500);
    execFileSync("xdotool", ["key", "Return"]);
    await a.see("2 models,", 20000);
    await a.go("Settings");
    await a.click("Extensions", "[role=tablist]");
    await a.click("Add your own");
    await a.type("Configuration", conf, "[role=dialog]");
    await a.click("Continue", "[role=dialog]");
    await a.see(`server-filesystem/dist/index.js ${dir}`);
    await a.shot("30-own");
    await a.click("Run and add", "[role=dialog]");
    await a.find("Remove Notes", undefined, 20000);
    await a.shot("31-extensions");
    await a.go("Installed");
    await a.js(`[...document.querySelectorAll('main li,main article,main tr,main div')].filter(e=>/qwen/i.test(e.innerText)&&[...e.querySelectorAll('button')].some(b=>b.innerText==='Chat')).at(-1).querySelectorAll('button').forEach(b=>b.innerText==='Chat'&&b.click())`);
    await a.find("Extensions, 1 on");
    const ask = async (text, tool) => {
      await a.type("Message", text);
      await a.click("Send");
      await a.until("the question", () => a.js(`return [...document.querySelectorAll('section[role=group]')].some(e=>e.innerText.includes(arguments[0]))`, tool), 90000);
      await sleep(400);
    };
    const reply = () => a.until("the reply", () => a.js(`return !document.querySelector('[aria-label="Stop"]')`), 90000);
    await ask(`Use read_text_file on ${dir}/shopping.txt and tell me what it says. /no_think`, "Allow Notes: Read Text File?");
    await a.shot("32-ask");
    await a.click("Allow once");
    await reply();
    assert.match(await a.js(`return [...document.querySelectorAll('article[aria-label=Reply]')].at(-1).innerText`), /lemon/i);
    await a.shot("33-read");
    await ask(`Use write_file to write the text hello to ${dir}/new.txt. /no_think`, "Allow Notes: Write File?");
    assert.ok(!existsSync(join(dir, "new.txt")), "nothing is written before the answer");
    await a.click("Don't allow");
    await a.until("the end", async () => { await a.js(`[...document.querySelectorAll('section[role=group] button')].find(b=>b.innerText==="Don't allow")?.click()`); return a.js(`return !document.querySelector('[aria-label="Stop"]')`); }, 90000);
    assert.ok(!existsSync(join(dir, "new.txt")), "nothing is written after a no");
    await ask(`I changed my mind and allow it now. Use write_file to write the text hello to ${dir}/new.txt. /no_think`, "Allow Notes: Write File?");
    await a.click("Allow once");
    await a.until("the file", () => existsSync(join(dir, "new.txt")), 10000);
    await a.click("Stop", undefined, 1500).catch(() => {});
    await a.shot("34-write");
  });
  await step("a workspace reads its folder, and saves and undoes a change after a yes", async () => {
    const dir = mkdtempSync(join(tmpdir(), "muse-space-"));
    await a.js(`const { invoke } = window.__TAURI_INTERNALS__; Promise.all([invoke('list_extensions').then((l) => Promise.all(l.filter((e) => e.enabled).map((e) => invoke('enable_extension', { id: e.id, on: false })))), invoke('list_skills').then((l) => Promise.all(l.filter((e) => e.enabled).map((e) => invoke('enable_skill', { id: e.id, on: false }))))])`);
    writeFileSync(join(dir, "ship.txt"), "speed = 4\nlives = 3\n");
    await a.go("Workspaces");
    await a.click("New workspace", "main");
    await a.click("Choose a folder", "[role=dialog]");
    const win = await a.until("the folder dialog", () => execFileSync("xdotool", ["search", "--onlyvisible", "--name", "Choose a folder"], { encoding: "utf8" }).trim().split("\n").at(-1));
    await sleep(700);
    execFileSync("xdotool", ["mousemove", "--window", win, "64", "97", "click", "1"]);
    await sleep(700);
    const [, w, h] = /WIDTH=(\d+)[\s\S]*HEIGHT=(\d+)/.exec(execFileSync("xdotool", ["getwindowgeometry", "--shell", win], { encoding: "utf8" }));
    execFileSync("xdotool", ["mousemove", "--window", win, String(w - 50), String(h - 24), "click", "1"]);
    await a.see(a.home, 10000, "[role=dialog]");
    await a.click("Cancel", "[role=dialog]");
    await a.js(`window.__TAURI_INTERNALS__.invoke('save_workspace', { workspace: { id: '', name: 'Ship', folder: arguments[0], instructions: '', model: null } })`, dir);
    await a.go("Home");
    await a.go("Workspaces");
    await a.see(dir, 20000);
    await a.find("New chat");
    await a.click("Model for new chats", "main");
    await a.js(`[...document.querySelectorAll('[role=option]')].find(o=>/qwen/i.test(o.innerText)).dispatchEvent(new MouseEvent('click',{bubbles:true}))`);
    await a.until("the model is kept", () => a.js(`return /qwen/i.test(document.querySelector('[aria-label="Model for new chats"]').innerText)`), 5000);
    await a.shot("40-workspace");
    await a.click("New chat", "main");
    await a.find("Message");
    await a.type("Message", "Use edit_file on ship.txt with old_text speed = 4 and new_text speed = 8 /no_think");
    await a.click("Send");
    const asked = () => a.js(`return [...document.querySelectorAll('section[role=group]')].some(e=>e.innerText.includes('Save this change?')&&e.innerText.includes('speed = 8'))`);
    const idle = () => a.js(`return !document.querySelector('[aria-label="Stop"]')`);
    for (let n = 1; ; n++) {
      await a.until("the change, or a reply without one", async () => (await asked()) || (await idle()), 90000);
      if (await asked()) break;
      if (readFileSync(join(dir, "ship.txt"), "utf8") !== "speed = 4\nlives = 3\n") throw new Error("the file changed without a question");
      if (n === 4) throw new Error("the model never asked for the right change");
      console.log(`      try ${n}: this small model called the tool wrongly, and nothing was changed`);
      await a.click("Regenerate");
      await sleep(600);
    }
    await sleep(400);
    await a.shot("41-change");
    if (!readFileSync(join(dir, "ship.txt"), "utf8").startsWith("speed = 4\n")) throw new Error("the file changed before the answer");
    await a.click("Save change");
    await a.until("the reply", () => a.js(`return !document.querySelector('[aria-label="Stop"]')`), 90000);
    if (readFileSync(join(dir, "ship.txt"), "utf8") !== "speed = 8\nlives = 3\n") throw new Error("the file was not changed as shown");
    await a.click("Change: ship.txt");
    await sleep(600);
    await a.click("Undo this change");
    await a.see("Change: ship.txt, undone");
    if (readFileSync(join(dir, "ship.txt"), "utf8") !== "speed = 4\nlives = 3\n") throw new Error("the change was not undone");
    await a.shot("42-undone");
  });
}
const windowOf = (name) => { try { return execFileSync("xdotool", ["search", "--onlyvisible", "--name", name], { encoding: "utf8" }).trim().split("\n")[0]; } catch { return ""; } };
const screenshot = (n) => execFileSync("import", ["-window", "root", `tests/e2e/shots/${n}.png`]);
const invoke = (cmd, args = {}) => a.js(`return window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1])`, cmd, args);
await step("a reminder is set from a sentence, and rings", async () => {
  await a.click("Reminders", "header[data-tauri-drag-region]");
  await a.type("Remind me", "in 4 seconds to check the oven");
  await a.see("Check the oven, today at");
  await a.click("Add", "[role=dialog]");
  await a.click("Close", "[role=dialog]");
  await a.until("the dialog to go", () => a.js(`return !document.querySelector('[role=dialog]')`));
  await a.see("Pombo reminds you", 15000);
  await a.shot("50-reminder");
  await a.click("Done", "[role=alertdialog]");
  await a.until("the reminder to go", () => a.js(`return !document.querySelector('[role=alertdialog]')`));
  assert.deepEqual(await invoke("list_reminders"), []);
});
await step("the talk key gives one permission to type, and only then", async () => {
  const s = await invoke("get_settings");
  await invoke("set_settings", { settings: { ...s, talkKey: "F9" } });
  const refused = (t) => a.js(`return window.__TAURI_INTERNALS__.invoke('type_text',{text:arguments[0]}).then(()=>false,()=>true)`, t);
  assert.equal(await refused("nobody asked"), true);
  await a.click("Reminders", "header[data-tauri-drag-region]");
  await a.find("Remind me");
  await a.js(`document.querySelector('[aria-label="Remind me"]').focus()`);
  for (let turn = 0; turn < 5; turn++) {
    await a.js(`const e = document.querySelector('[aria-label="Remind me"]'); e.focus(); e.select()`);
    execFileSync("xdotool", ["keydown", "F9"]);
    await sleep(400);
    execFileSync("xdotool", ["keyup", "F9"]);
    await sleep(4200);
    await a.js(`document.querySelector('[aria-label="Remind me"]').select()`);
    await invoke("type_text", { text: "Olá, at 6\ncall Zoë" });
    await a.until("the words", () => a.js(`return document.querySelector('[aria-label="Remind me"]').value==='Olá, at 6 call Zoë'`), 5000).catch(async (e) => { throw new Error(`${e.message}: ${await a.js(`return document.querySelector('[aria-label="Remind me"]').value`)}`); });
  }
  assert.equal(await refused("twice"), true);
  await a.click("Close", "[role=dialog]");
  await a.until("the dialog to go", () => a.js(`return !document.querySelector('[role=dialog]')`));
  await invoke("set_settings", { settings: { ...s, talkKey: null } });
});
await step("two features cannot share a key", async () => {
  const s = await invoke("get_settings");
  assert.equal(await a.js(`return window.__TAURI_INTERNALS__.invoke('set_settings',{settings:arguments[0]}).then(()=>false,()=>true)`, { ...s, talkKey: s.pomboKey }), true);
  assert.equal((await invoke("get_settings")).talkKey, null);
});
if (gguf) {
  await step("Pombo's window opens with its keys, answers, and closes", async () => {
    const before = (await invoke("list_conversations", { search: "" })).length;
    execFileSync("xdotool", ["key", "ctrl+shift+space"]);
    const win = await a.until("Pombo's window", () => windowOf("^Pombo$"), 10000);
    await sleep(1800);
    execFileSync("xdotool", ["windowfocus", win]);
    execFileSync("xdotool", ["type", "--delay", "12", "Say hello"]);
    await sleep(300);
    screenshot("51-pombo");
    execFileSync("xdotool", ["key", "Return"]);
    await a.until("an answer", async () => { const l = await invoke("list_conversations", { search: "" }); if (l.length !== before + 1) return false; const m = await invoke("get_messages", { id: l[0].id }); return m.length === 2 && m[1].status === "done" && m[1].content.trim(); }, 90000);
    await sleep(900);
    screenshot("52-pombo-answer");
    execFileSync("xdotool", ["key", "ctrl+shift+space"]);
    await a.until("the window to close", () => !windowOf("^Pombo$"), 5000);
  });
  await step("a question about a PDF is answered from the right page", async () => {
    await a.go("Installed");
    await a.click("Chat", "main");
    await a.find("Message");
    const pdf = readFileSync("crates/muse-core/tests/files/harbour.pdf").toString("base64");
    await a.js(`const f = new File([Uint8Array.from(atob(arguments[0]), c => c.charCodeAt(0))], 'harbour.pdf', { type: 'application/pdf' }); const t = new DataTransfer(); t.items.add(f); document.querySelector('[data-drop]').dispatchEvent(Object.assign(new Event('drop', { bubbles: true, cancelable: true }), { dataTransfer: t }))`, pdf);
    await a.see("12 pages", 15000);
    await a.type("Message", "What was the lighthouse keeper paid? /no_think");
    await a.shot("53-document");
    await a.click("Send");
    await a.until("the reply", () => a.js(`return !document.querySelector('[aria-label="Stop"]') && document.querySelectorAll('article[aria-label=Reply]').length>0`), 110000);
    await a.shot("54-document-answer");
    const said = await a.js(`return [...document.querySelectorAll('article[aria-label=Reply]')].at(-1).innerText`);
    if (!/412/.test(said)) throw new Error(`the answer did not have the fact: ${said.slice(0, 200)}`);
  });
}
await step("a reminder is understood in another language", async () => {
  await a.click("Reminders", "header[data-tauri-drag-region]");
  await a.type("Remind me", "recuérdame en 20 minutos llamar a Ana");
  await a.see(/Llamar a Ana/, 5000, "[role=dialog]");
  await a.click("Add", "[role=dialog]");
  const l = await a.until("the reminder", async () => { const r = await invoke("list_reminders"); return r.length === 1 && r; });
  const minutes = (new Date(l[0].at) - Date.now()) / 60000;
  assert.ok(minutes > 18 && minutes < 21, `${minutes} minutes`);
  await a.shot("55-reminder-es");
  await invoke("remove_reminder", { id: l[0].id });
  await a.click("Close", "[role=dialog]");
  await a.until("the dialog to go", () => a.js(`return !document.querySelector('[role=dialog]')`));
});
if (gguf) {
  await step("Pombo remembers what is said, and a backup brings it back", async () => {
    await a.go("Installed");
    await a.click("Chat", "main");
    await a.find("Message");
    await a.type("Message", "My name is Zoe.");
    await a.click("Send");
    await a.until("the memory", async () => (await invoke("list_memories")).some((m) => /Zoe/.test(m.text)), 10000);
    await a.until("the reply", () => a.js(`return !document.querySelector('[aria-label="Stop"]')`), 90000);
    const file = join(mkdtempSync(join(tmpdir(), "muse-backup-")), "mine.fluffin");
    const choose = async (title) => {
      const win = await a.until("the file dialog", () => windowOf(title), 8000);
      await sleep(700);
      execFileSync("xdotool", ["windowfocus", win]);
      execFileSync("xdotool", ["key", title === "Save a backup" ? "ctrl+a" : "ctrl+l"]);
      execFileSync("xdotool", ["type", "--delay", "8", file]);
      await sleep(500);
      execFileSync("xdotool", ["key", "Return"]);
    };
    await a.go("Settings");
    await a.click("Application", "[role=tablist]");
    await a.click("Save backup", "main");
    await choose("Save a backup");
    await a.until("the file", () => existsSync(file), 10000);
    await a.click("Pombo", "[role=tablist]");
    await a.see("What Pombo remembers");
    await a.shot("56-memory");
    const [m] = await invoke("list_memories");
    await a.click(`Forget: ${m.text}`);
    await a.until("it to be gone", async () => !(await invoke("list_memories")).length);
    const chats = (await invoke("list_conversations", { search: "" })).length;
    await a.click("Application", "[role=tablist]");
    await a.click("Choose file", "main");
    await choose("Choose a backup");
    await a.see("Bring this backup back?", 10000);
    await a.shot("57-backup");
    await a.click("Bring back", "[role=dialog]");
    await a.until("the memory to be back", async () => (await invoke("list_memories")).some((x) => x.text === m.text), 10000);
    assert.equal((await invoke("list_conversations", { search: "" })).length, chats, "no chat was doubled or lost");
    await a.until("the dialog to go", () => a.js(`return !document.querySelector('[role=dialog]')`));
  });
  await step("marked text opens in Pombo's window and is worked on", async () => {
    await a.click("Reminders", "header[data-tauri-drag-region]");
    await a.type("Remind me", "the cat sit on the mat");
    await a.js(`const e = document.querySelector('[aria-label="Remind me"]'); e.focus(); e.select()`);
    const before = (await invoke("list_conversations", { search: "" })).length;
    execFileSync("xdotool", ["key", "ctrl+shift+e"]);
    const win = await a.until("Pombo's window", () => windowOf("^Pombo$"), 10000);
    await sleep(1800);
    screenshot("58-marked");
    execFileSync("xdotool", ["windowfocus", win]);
    execFileSync("xdotool", ["type", "--delay", "12", "Fix the grammar"]);
    execFileSync("xdotool", ["key", "Return"]);
    const m = await a.until("an answer", async () => { const l = await invoke("list_conversations", { search: "" }); if (l.length !== before + 1) return false; const x = await invoke("get_messages", { id: l[0].id }); return x.length === 2 && x[1].status === "done" && x; }, 90000);
    assert.match(m[0].content, /the cat sit on the mat/);
    await sleep(700);
    screenshot("59-marked-answer");
    execFileSync("xdotool", ["key", "ctrl+shift+space"]);
    await a.until("the window to close", () => !windowOf("^Pombo$"), 5000);
    await a.click("Close", "[role=dialog]");
    await a.until("the dialog to go", () => a.js(`return !document.querySelector('[role=dialog]')`));
  });
}
await step("data survives a restart and nothing is left running", async () => {
  const home = a.home;
  await a.quit();
  const alive = execFileSync("ps", ["-eo", "stat,comm,args"], { encoding: "utf8" }).split("\n").filter((l) => !l.startsWith("Z"));
  assert.deepEqual(alive.filter((l) => /^\S+\s+llama-server\s/.test(l)), [], "an engine process was left behind");
  assert.deepEqual(alive.filter((l) => /^\S+\s+\S+\s+\S*node .*server-filesystem/.test(l)), [], "an extension was left running");
  assert.ok(existsSync(home));
  a = await launch({ home, bin: bin && resolve(bin) });
  await a.see("Welcome to Fluffin.");
  await a.go("Settings");
  await a.click("Performance", "[role=tablist]");
  assert.equal(await a.js(`return document.querySelector('[aria-label="Processor threads"]').value`), "3");
  if (gguf) {
    await a.go("Chat");
    if (process.env.MUSE_E2E_TOOL_GGUF) {
      await a.click("Use read_text_file on");
      await a.see("Notes: Write File, not allowed");
      await a.click("Name three primary colours.");
    }
    await a.see("Write a long story about the sea.");
    await a.go("Benchmarks");
    await a.see("Comparison");
  }
});
await a.quit().catch(() => a.kill());
console.log(failed ? `${failed} step(s) failed` : "All steps passed");
process.exit(failed ? 1 : 0);
