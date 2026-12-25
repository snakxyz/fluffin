// Drives the real app with a real engine. No mocks.
//   MUSE_E2E_GGUF  a small GGUF chat model to import
//   MUSE_E2E_ONLINE=1 also reads the live catalogue and starts a real download
//   MUSE_E2E_BIN   a folder holding llama-server (and ollama, optionally)
//   MUSE_E2E_VOICE a folder with the voice files, to hear the companion speak
//   MUSE_E2E_TOOL_GGUF and MUSE_E2E_FILES, to use an extension: a chat model that can use tools,
//                  and crates/muse-core/extensions/files after "npm ci"
//   xvfb-run -a -s "-screen 0 1400x900x24" npm run test:e2e
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { launch, sleep } from "./driver.mjs";

const { MUSE_E2E_GGUF: gguf, MUSE_E2E_BIN: bin } = process.env;
const online = !!process.env.MUSE_E2E_ONLINE;
let a = await launch({ bin: bin && resolve(bin) });
let failed = 0;
async function step(name, fn) {
  if (failed && !process.env.MUSE_E2E_KEEP_GOING) return console.log(`skip  ${name}`);
  const t = Date.now();
  try { await fn(); console.log(`ok    ${name} (${Date.now() - t} ms)`); } catch (e) {
    failed++;
    console.log(`FAIL  ${name}: ${e.message}`);
    await a.shot(`fail-${failed}`).catch(() => {});
    await a.js(`dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}))`).catch(() => {});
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
  await a.click("Open Muse AI");
  await a.see("Welcome to Muse AI.");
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
  for (const [p, t, n] of [["Muse models", "Meta's open models", "05-explore"], ["Installed", "Engines", "06-models"], ["Performance", "Writing speed", "07-performance"], ["Benchmarks", "Run a benchmark", "08-benchmarks"], ["Settings", "Theme", "09-settings"]]) {
    await a.go(p);
    await a.see(t);
    await a.shot(n);
  }
});
await step("settings change the app", async () => {
  await a.click("Light");
  await a.until("light theme", () => a.js(`return document.documentElement.dataset.theme==='light'`));
  await a.shot("10-light");
  await a.click("Performance", "[role=tablist]");
  await a.type("Processor threads", "3\n");
  await a.see("Default context");
  await a.shot("11-settings-performance");
  await a.click("Privacy", "[role=tablist]");
  await a.see("What Muse AI connects to");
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
    await a.js(`location.reload()`);
    await a.go("Settings");
    await a.click("Companion", "[role=tablist]");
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
if (online) {
  // The Muse models are 10 GB and more, so the transfer is started, watched, paused and cancelled.
  await step("offers only Muse models, and downloads one after asking", async () => {
    await a.go("Home");
    await a.until("recommendations", () => a.js(`return document.querySelectorAll('[aria-label="Muse models"] [role=tab]').length>=3`), 60000);
    await sleep(900);
    await a.shot("20-home-live");
    await a.go("Muse models");
    await a.until("the models", () => a.js(`return document.querySelectorAll('main li h2').length>=3`), 30000);
    const names = await a.js(`return [...document.querySelectorAll('main li h2')].map(h=>h.innerText)`);
    assert.ok(names.every((n) => n.startsWith("Muse ")), names.join());
    await a.shot("21-explore-live");
    await a.js(`document.querySelector('main li h2 button').click()`);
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
    await a.click("Stop", undefined, 1500).catch(() => {}); // a fast model may already be done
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
// A model that can use tools, and the folder of the real Files extension with its packages.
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
}
await step("data survives a restart and nothing is left running", async () => {
  const home = a.home;
  await a.quit();
  // A process in state Z has ended and only waits for the system to clear its entry.
  const alive = execFileSync("ps", ["-eo", "stat,comm,args"], { encoding: "utf8" }).split("\n").filter((l) => !l.startsWith("Z"));
  assert.deepEqual(alive.filter((l) => /^\S+\s+llama-server\s/.test(l)), [], "an engine process was left behind");
  assert.deepEqual(alive.filter((l) => /^\S+\s+\S+\s+\S*node .*server-filesystem/.test(l)), [], "an extension was left running");
  assert.ok(existsSync(home));
  a = await launch({ home, bin: bin && resolve(bin) });
  await a.see("Welcome to Muse AI.");
  await a.go("Settings");
  await a.click("Performance", "[role=tablist]");
  assert.equal(await a.js(`return document.querySelector('[aria-label="Processor threads"]').value`), "3");
  if (gguf) {
    await a.go("Chat");
    if (process.env.MUSE_E2E_TOOL_GGUF) {
      await a.see("Notes: Write File, not allowed"); // the newest conversation, with what its tools did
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
