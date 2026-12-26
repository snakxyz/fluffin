// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { rmSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const PORT = 9333, shots = resolve("windows-shots");
const folder = process.env.FLUFFIN_SETUP ?? "target/release/bundle/nsis";
const setup = resolve(folder, readdirSync(folder).find((f) => f.endsWith("-setup.exe")));
const app = join(process.env.LOCALAPPDATA, "Fluffin", "fluffin.exe");
mkdirSync(shots, { recursive: true });

async function until(what, fn, ms = 20000) {
  const end = Date.now() + ms;
  let last;
  do { try { const v = await fn(); if (v) return v; } catch (e) { last = e; } await sleep(150); } while (Date.now() < end);
  throw new Error(`Timed out waiting for ${what}${last ? ` (${last.message})` : ""}`);
}
const shell = (script) => execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script], { encoding: "utf8" }).trim();
const pids = () => shell("(Get-Process fluffin -ErrorAction SilentlyContinue).Id -join ','").split(",").filter(Boolean);
const press = (keys) => shell(`Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.SendKeys]::SendWait('${keys}')`);
const screen = (name) => shell(`Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $i=New-Object System.Drawing.Bitmap $b.Width,$b.Height; [System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size); $i.Save('${join(shots, name + ".png")}')`);

async function connect(target) {
  const ws = new WebSocket(target.webSocketDebuggerUrl), waiting = new Map();
  await new Promise((ok, no) => { ws.onopen = ok; ws.onerror = () => no(new Error("no debugger")); });
  let n = 0;
  ws.onmessage = ({ data }) => { const m = JSON.parse(data), w = waiting.get(m.id); if (w) { waiting.delete(m.id); m.error ? w[1](new Error(m.error.message)) : w[0](m.result); } };
  const send = (method, params = {}) => new Promise((ok, no) => { waiting.set(++n, [ok, no]); ws.send(JSON.stringify({ id: n, method, params })); });
  const js = async (code) => {
    const r = await send("Runtime.evaluate", { expression: `(async()=>{${code}})()`, awaitPromise: true, returnByValue: true, generatePreview: true, userGesture: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.preview?.properties?.map((p) => p.value).join(": ") ?? r.exceptionDetails.exception?.description ?? r.exceptionDetails.exception?.value?.message ?? JSON.stringify(r.exceptionDetails.exception?.value));
    return r.result.value;
  };
  return {
    js,
    invoke: (cmd, args = {}) => js(`return window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`),
    see: (text, ms) => until(`"${text}"`, () => js(`return document.body.innerText.includes(${JSON.stringify(text)})`), ms),
    click: (text, ms) => until(`the button "${text}"`, () => js(`const b=[...document.querySelectorAll('button,[role=tab],[role=switch],a')].find(e=>(e.getAttribute('aria-label')||e.innerText||'').trim()===${JSON.stringify(text)}&&e.checkVisibility()&&!e.disabled);b?.click();return !!b`), ms),
    shot: async (name) => { await sleep(900); writeFileSync(join(shots, `${name}.png`), Buffer.from((await send("Page.captureScreenshot")).data, "base64")); },
  };
}
async function windowNamed(label, ms = 30000) {
  return until(`the window ${label}`, async () => {
    for (const t of await (await fetch(`http://127.0.0.1:${PORT}/json`)).json()) {
      if (t.type !== "page") continue;
      const w = await connect(t);
      if (await w.js("return window.__TAURI_INTERNALS__?.metadata.currentWindow.label") === label) return w;
    }
  }, ms);
}
const LIST = join(tmpdir(), "windows.ps1");
writeFileSync(LIST, `Add-Type @'
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public class W { delegate bool E(IntPtr h, IntPtr l); [DllImport("user32.dll")] static extern bool EnumWindows(E e, IntPtr l); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n); [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R r); [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint c); [StructLayout(LayoutKind.Sequential)] public struct R { public int l,t,r,b; }
public static string List(uint pid) { var o=new List<string>(); EnumWindows((h,l)=>{ uint p; GetWindowThreadProcessId(h,out p); if((pid==0||p==pid)&&IsWindowVisible(h)){ var a=new StringBuilder(200); var c=new StringBuilder(200); GetWindowText(h,a,200); GetClassName(h,c,200); R r; GetWindowRect(h,out r); o.Add(a+" ["+c+"] "+(r.r-r.l)+"x"+(r.b-r.t)+" at "+r.l+","+r.t+(IsIconic(h)?" minimised":"")+" owner "+GetWindow(h,4)); } return true; },IntPtr.Zero); return string.Join("; ",o); } }
'@
[W]::List([uint32]$args[0])`);
const POINTER = join(tmpdir(), "pointer.ps1");
writeFileSync(POINTER, `Add-Type 'using System; using System.Runtime.InteropServices; public class M { [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f,int x,int y,uint d,UIntPtr e); }'
[void][M]::SetProcessDPIAware()
if ($args[0] -eq "click") { [void][M]::SetCursorPos($args[1],$args[2]); Start-Sleep -Milliseconds 120; [M]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 40; [M]::mouse_event(4,0,0,0,[UIntPtr]::Zero) }
else { 1..12 | % { [M]::mouse_event(1,9,5,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 15 } }`);
const pointer = (...a) => execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", POINTER, ...a.map(String)]);
const visible = (when, all) => { const v = execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", LIST, all ? "0" : pids()[0]], { encoding: "utf8" }).trim(); console.log(`      windows ${when}: ${v}`); return v; };
function picture(name) {
  try {
    const b = shell(`Add-Type -AssemblyName System.Drawing; $i=[System.Drawing.Image]::FromFile('${join(shots, name + ".png")}'); $h=[int](900*$i.Height/$i.Width); $n=New-Object System.Drawing.Bitmap $i,900,$h; $m=New-Object IO.MemoryStream; $c=[System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders()|?{$_.MimeType -eq 'image/jpeg'}; $p=New-Object System.Drawing.Imaging.EncoderParameters 1; $p.Param[0]=New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality,[long]45); $n.Save($m,$c,$p); [Convert]::ToBase64String($m.ToArray())`);
    console.log(`PICTURE ${name} ${b}`);
  } catch (e) { console.log(`no picture: ${e.message.slice(0, 300)}`); }
}
function facts() {
  console.log(shell(`Get-Process fluffin,msedgewebview2 -ErrorAction SilentlyContinue | Select-Object Id,ProcessName,MainWindowTitle,Responding | Format-Table | Out-String -Width 160; Get-NetTCPConnection -State Listen -LocalPort ${PORT} -ErrorAction SilentlyContinue | Out-String; Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Select-Object -First 1 -ExpandProperty CommandLine; Get-WinEvent -FilterHashtable @{LogName='Application';Level=2} -MaxEvents 3 -ErrorAction SilentlyContinue | Format-List TimeCreated,Message | Out-String -Width 200; Get-ChildItem "$env:APPDATA\\app.museai.desktop","$env:LOCALAPPDATA\\app.museai.desktop" -Recurse -Filter *.log* -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch 'EBWebView' } | ForEach-Object { $_.FullName; Get-Content $_.FullName -Tail 15 }`));
}
const env = { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}` };
const open = () => spawn(app, [], { env, detached: true, stdio: "ignore" }).unref();
const results = [];
async function step(name, fn) {
  const t = Date.now();
  try { await fn(); console.log(`ok    ${name} (${Date.now() - t} ms)`); results.push(true); } catch (e) { console.log(`FAIL  ${name}: ${e.message}`); results.push(false); try { screen(`fail-${results.length}`); picture(`fail-${results.length}`); facts(); } catch (x) { console.log(x.message.slice(0, 400)); } }
}

for (const root of ["HKLM", "HKCU"]) shell(`$k='${root}:\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments'; New-Item -Path $k -Force | Out-Null; Set-ItemProperty -Path $k -Name 'fluffin.exe' -Value '--remote-debugging-port=${PORT}'`);
if (process.env.GITHUB_ACTIONS) shell("$k='HKLM:\\Software\\Policies\\Microsoft\\Edge'; if(!(Test-Path $k)){New-Item -Path $k -Force | Out-Null}; Set-ItemProperty -Path $k -Name HideFirstRunExperience -Value 1 -Type DWord");
let main;
await step("installs without questions and opens", async () => {
  execFileSync(setup, ["/S"], { stdio: "inherit" });
  await until("the program", () => existsSync(app));
  open();
  main = await windowNamed("main", 60000);
  await main.click("Set up this computer", 30000);
  await main.see("This computer is ready", 60000);
  await main.shot("1-ready");
  await main.click("Open Fluffin");
  await main.see("Welcome to Fluffin.");
  await main.shot("2-home");
});
await step("scanned pages and photos become text", async () => {
  for (const [name, words] of [["scanned.pdf", ["lighthouse", "412"]], ["receipt.jpg", ["Bakery", "18.40"]]]) {
    const b = readFileSync(`crates/muse-core/tests/files/${name}`).toString("base64");
    const d = await main.js(`return window.__TAURI_INTERNALS__.invoke('read_document', Uint8Array.from(atob('${b}'),c=>c.charCodeAt(0)), { headers: { name: '${name}' } })`);
    console.log(`      ${name}: ${JSON.stringify(d.pages)}`);
    for (const w of words) assert.ok(d.pages.join(" ").includes(w), `${w} is missing`);
  }
});
await step("memory and looks are kept", async () => {
  await main.invoke("add_memory", { text: "My name is Test" });
  const s = await main.invoke("get_settings");
  await main.invoke("set_settings", { settings: { ...s, hat: "wizard" } });
  assert.deepEqual((await main.invoke("list_memories")).map((m) => m.text), ["My name is Test"]);
  await main.click("Settings");
  await main.click("Pombo");
  await main.see("My name is Test");
  await main.shot("3-pombo");
});
const FRONT = join(tmpdir(), "front.ps1");
writeFileSync(FRONT, `Add-Type 'using System; using System.Text; using System.Runtime.InteropServices; public class F { [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h,StringBuilder s,int n); [DllImport("user32.dll")] public static extern IntPtr GetOpenClipboardWindow(); [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber(); }'
$s=New-Object System.Text.StringBuilder 200;[void][F]::GetWindowText([F]::GetForegroundWindow(),$s,200)
"front=$s open=$([F]::GetOpenClipboardWindow()) changes=$([F]::GetClipboardSequenceNumber())"`);
const front = () => execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", FRONT], { encoding: "utf8" }).trim();
for (const round of [1, 2, 3]) await step(`text marked in another program is read and replaced (${round})`, async () => {
  const file = join(tmpdir(), "marked.txt"), script = join(tmpdir(), "marked.ps1");
  writeFileSync(script, `Add-Type -AssemblyName System.Windows.Forms
$f=New-Object System.Windows.Forms.Form;$f.Text='Marked';$f.StartPosition='Manual';$f.Left=100;$f.Top=100;$f.TopMost=$true;$f.Width=700;$f.Height=300
$t=New-Object System.Windows.Forms.TextBox;$t.Multiline=$true;$t.Dock='Fill';$t.HideSelection=$false;$t.Text='keep this. ${round} has a mistake';$f.Controls.Add($t)
$f.Add_Shown({$f.Activate();$t.Focus();$t.Select(11,15)})
$c=New-Object System.Windows.Forms.Timer;$c.Interval=200;$c.Add_Tick({[IO.File]::WriteAllText('${file}',$t.Text)});$c.Start()
[System.Windows.Forms.Application]::Run($f)`);
  rmSync(file, { force: true });
  shell("Set-Clipboard 'my own clipboard'");
  const other = spawn("powershell", ["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File", script], { stdio: "ignore" });
  try {
    await until("the other program", () => existsSync(file) && readFileSync(file, "utf8").includes("mistake"));
    await sleep(800);
    pointer("click", 300, 114);
    await sleep(300);
    console.log(`      before: ${front()}`);
    press("^+e");
    const pombo = await windowNamed("pombo");
    await pombo.see(`${round} has a mistake`, 8000).catch((e) => { console.log(`      after: ${front()}`); screen("4-marked"); shell("(Get-Process fluffin).MainWindowTitle"); void pombo.invoke("hide_little").catch(() => {}); throw e; });
    screen("4-marked");
    assert.equal(shell("Get-Clipboard"), "my own clipboard");
    await pombo.js("return window.__TAURI_INTERNALS__.invoke('replace_text',{text:'I made a mistake'}).catch(e=>{throw new Error(JSON.stringify(e))})").catch((e) => { console.log(`      after: ${front()}`); throw e; });
    await until("the new text", () => readFileSync(file, "utf8") === "keep this. I made a mistake", 8000).catch((e) => { throw new Error(`${e.message}: ${readFileSync(file, "utf8")}`); });
    screen("5-replaced");
    assert.equal(shell("Get-Clipboard"), "my own clipboard");
  } finally { other.kill(); }
});
await step("Pombo sees another program and types into it after a yes, and stops at once in every way", async () => {
  const queue = [];
  let wait = 0, asked = 0;
  const server = createServer((q, r) => {
    let body = "";
    q.on("data", (d) => (body += d)).on("end", async () => {
      if (q.url.endsWith("/models")) return r.setHeader("content-type", "application/json").end(JSON.stringify({ object: "list", data: [{ id: "scripted", object: "model" }] }));
      asked++;
      if (wait) await sleep(wait);
      if (r.destroyed || r.socket?.destroyed) return;
      const next = queue.shift(), seen = JSON.parse(body).messages.at(-1).content;
      console.log(`      the model gets: ${JSON.stringify(seen).slice(0, 260)}`);
      const delta = next ? { role: "assistant", tool_calls: [{ index: 0, id: `c${Date.now()}`, type: "function", function: { name: next[0], arguments: JSON.stringify(next[1]) } }] } : { role: "assistant", content: "It is written." };
      r.setHeader("content-type", "text/event-stream");
      r.end([{ choices: [{ index: 0, delta }] }, { choices: [{ index: 0, delta: {}, finish_reason: next ? "tool_calls" : "stop" }] }].map((x) => `data: ${JSON.stringify({ id: "x", object: "chat.completion.chunk", ...x })}\n\n`).join("") + "data: [DONE]\n\n");
    });
  }).listen(9444, "127.0.0.1");
  const file = join(tmpdir(), "used.txt");
  const exe = join(tmpdir(), "paper.exe");
  const build = join(tmpdir(), "paper.ps1");
  writeFileSync(build, `Add-Type -OutputAssembly '${exe}' -OutputType WindowsApplication -ReferencedAssemblies System.Windows.Forms,System.Drawing -TypeDefinition @'
using System; using System.IO; using System.Windows.Forms; class P { [STAThread] static void Main(string[] a) { var f=new Form{Text="Paper",Width=700,Height=300}; var t=new TextBox{Multiline=true,Dock=DockStyle.Fill,Text="start "}; f.Controls.Add(t); f.Shown+=(s,e)=>{f.Activate();t.Focus();t.Select(6,0);}; var c=new Timer{Interval=200}; c.Tick+=(s,e)=>File.WriteAllText(a[0],t.Text); c.Start(); Application.Run(f); } }
'@`);
  execFileSync("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", build]);
  const other = spawn(exe, [file], { stdio: "ignore" });
  visible("before the PC is used");
  const paper = () => readFileSync(file, "utf8");
  try {
    await until("the other program", () => existsSync(file) && paper().includes("start"));
    const s = await main.invoke("get_settings");
    await main.invoke("set_settings", { settings: { ...s, usePc: true, customServers: [{ id: "test", name: "Test", url: "http://127.0.0.1:9444" }] } });
    const c = await main.invoke("create_conversation", { model: "custom-test:scripted", workspace: null, params: { systemPrompt: "", pc: true } });
    const talk = async (...calls) => {
      queue.push(...calls);
      await main.invoke("send_message", { request: { conversationId: c.id, content: "Do it", images: [], documents: [] } });
      const step = await until("the question", async () => (await main.invoke("get_messages", { id: c.id })).at(-1).steps.find((x) => x.state === "asking"), 20000);
      visible("at the question");
      await main.invoke("answer_tool", { step: step.id, answer: "chat" });
    };
    const last = async () => (await main.invoke("get_messages", { id: c.id })).at(-1);
    await talk(["switch_window", { title: "Paper" }], ["look_at_screen", {}], ["type_text", { text: "Pombo was here" }]);
    const m = await until("the end", async () => { const m = await last(); return m.status !== "streaming" && m; }, 40000);
    console.log(`      ${m.status}: ${m.steps.map((x) => `${x.title} [${x.state}] ${x.state === "failed" ? x.result : ""}`).join("; ")}`);
    visible("after the task");
    screen("5a-after");
    await until("the typed text", () => paper() === "start Pombo was here", 5000).catch((e) => { throw new Error(`${e.message}: ${paper()}`); });
    visible("of every program after the task", true);
    const typing = async (how, stop) => {
      const from = paper().length;
      queue.length = 0;
      await talk(["switch_window", { title: "Paper" }], ["type_text", { text: "x".repeat(4000) }]);
      await until("typing", () => paper().length > from + 20, 20000);
      stop();
      const m = await until(`the stop by ${how}`, async () => { const m = await last(); return m.status !== "streaming" && m; }, 10000);
      await sleep(700);
      const typed = paper().length;
      await sleep(900);
      console.log(`      ${how} after ${typed - from} letters: ${m.status}`);
      assert.equal(m.status, "stopped");
      assert.ok(paper().length === typed && typed - from < 3900, `${how}: ${typed} then ${paper().length}`);
    };
    await typing("F9", () => press("{F9}"));
    await typing("the mouse", () => pointer("move"));
    await typing("the escape key", () => press("{ESC}"));
    queue.length = 0;
    await talk(["switch_window", { title: "Paper" }], ["look_at_screen", {}], ["type_text", { text: "never" }]);
    await sleep(300);
    wait = 9000;
    await sleep(2500);
    const at = /Pombo \[[^\]]*\] (\d+)x(\d+) at (-?\d+),(-?\d+)/.exec(visible("while he thinks"));
    assert.ok(at, "his bar is not there");
    screen("5b-using");
    const bar = await windowNamed("ear");
    const spot = await bar.js("const r=document.querySelector('[aria-label=Stop]').getBoundingClientRect(),d=devicePixelRatio;return [(r.x+r.width/2)*d,(r.y+r.height/2)*d]");
    pointer("click", Math.round(+at[3] + spot[0]), Math.round(+at[4] + spot[1]));
    const m2 = await until("the stop by his button", async () => { const m = await last(); return m.status !== "streaming" && m; }, 5000);
    console.log(`      his Stop button: ${m2.status}`);
    assert.equal(m2.status, "stopped");
    assert.ok(!paper().includes("never"));
    wait = 0;
    queue.length = 0;
    await sleep(1200);
    const where = /Paper \[[^\]]*\] (\d+)x(\d+) at (-?\d+),(-?\d+)/.exec(visible("before a click", true));
    const size = shell("Add-Type -AssemblyName System.Windows.Forms; $b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \"$($b.Width) $($b.Height)\"").split(" ").map(Number);
    const spot2 = { x: Math.round(((+where[3] + +where[1] / 2) / size[0]) * 1000), y: Math.round(((+where[4] + +where[2] / 2) / size[1]) * 1000) };
    await talk(["switch_window", { title: "Paper" }], ["look_at_screen", {}], ["click", spot2], ["type_text", { text: "clicked" }]);
    await sleep(2600);
    screen("5d-click");
    const m3 = await until("the click", async () => { const m = await last(); return m.status !== "streaming" && m; }, 30000);
    console.log(`      ${m3.status}: ${m3.steps.map((x) => `${x.title} [${x.state}] ${x.state === "failed" ? x.result : ""}`).join("; ")}`);
    assert.ok(m3.steps.every((x) => x.state === "done"), "a step failed");
    await until("the text after the click", () => paper().includes("clicked"), 5000);
    screen("5e-done");
    queue.length = 0;
    const csharp = "using System;\nusing System.IO;\nclass P { static void Main() { Console.WriteLine(\"sum \" + (40 + 2)); } }\n";
    queue.push(["write_file", { path: "windows-test/sum.cs", content: csharp }], ["run_program", { command: "csc /nologo sum.cs", folder: "windows-test" }], ["run_program", { command: "sum.exe", folder: "windows-test" }], ["write_file", { path: "windows-test/index.html", content: "<title>Pombo page</title><h1>Made by Pombo</h1>" }], ["open_file", { path: "windows-test/index.html" }]);
    await main.invoke("send_message", { request: { conversationId: c.id, content: "Make a small program", images: [], documents: [] } });
    const q = await until("the question about the file", async () => (await last()).steps.find((x) => x.state === "asking"), 20000);
    assert.equal(q.change.path, "windows-test/sum.cs");
    await main.invoke("answer_tool", { step: q.id, answer: "chat" });
    const made = await until("the program", async () => { const m = await last(); return m.status !== "streaming" && m; }, 60000);
    console.log(`      ${made.status}: ${made.steps.map((x) => `${x.title} [${x.state}] ${JSON.stringify(x.result)}`).join("; ")}`);
    assert.deepEqual(made.steps.map((x) => x.state), ["done", "done", "done", "done", "done"]);
    assert.match(made.steps[2].result, /sum 42/);
    await until("the page", () => /Pombo page/.test(visible("after the page", true)), 40000);
    screen("5f-page");
    await main.js("window.__away=[];const i=window.__TAURI_INTERNALS__;await i.invoke('plugin:event|listen',{event:'main:away',target:{kind:'Any'},handler:i.transformCallback(e=>window.__away.push(e.payload))})");
    await bar.invoke("show_main");
    await until("the news that the window is back", () => main.js("return window.__away.at(-1)===false"), 8000);
    await main.invoke("plugin:window|minimize", { label: "main" });
    await until("the news that the window is away", () => main.js("return window.__away.at(-1)===true"), 8000);
    const ticks = await main.js("let n=0;const t=setInterval(()=>n++,50);await new Promise(r=>setTimeout(r,2500));clearInterval(t);return n");
    console.log(`      a hidden window still ticks ${ticks} times in 2.5 s`);
    assert.ok(ticks > 30, "the call would run slowly behind other windows");
    await main.invoke("show_ear", { state: "call-listening" });
    await sleep(1200);
    screen("5g-call");
    const smooth = await bar.js("let n=0,worst=0,last=performance.now();const end=last+2000;await new Promise(d=>{const f=t=>{n++;worst=Math.max(worst,t-last);last=t;t<end?requestAnimationFrame(f):d()};requestAnimationFrame(f)});return [n/2,worst]");
    console.log(`      the bar draws ${smooth[0].toFixed(0)} pictures a second, longest gap ${smooth[1].toFixed(0)} ms`);
    await main.invoke("show_ear", { state: null });
    await until("the call bar to leave", () => !/Pombo \[/.test(visible("after the call")), 6000);
    queue.length = 0;
    const before = asked;
    if (process.env.GITHUB_ACTIONS) shell("Set-ItemProperty HKLM:\\SOFTWARE\\Policies\\Microsoft\\Edge HideFirstRunExperience 1 -Type DWord");
    for (const [say, sign] of [["Open Google", /google|edge|chrome/i], ["bro open a new tab please", /new tab/i], ["open calculator", /calculator/i]]) {
      await main.invoke("send_message", { request: { conversationId: c.id, content: say, images: [], documents: [] } });
      const d = await until(say, async () => { const m = await last(); return m.status !== "streaming" && m; }, 20000);
      await sleep(1500);
      const all = visible(`after “${say}”`, true);
      console.log(`      “${say}”: ${d.status}, ${d.content}, ${d.steps.map((x) => `${x.title} [${x.state}]`)}`);
      assert.deepEqual([d.status, d.content, d.steps.length, d.steps[0].state], ["done", "Done.", 1, "done"]);
      assert.match(all, sign);
    }
    assert.equal(asked, before, "the model was asked");
    screen("5c-opened");
    pointer("move");
    await until("his bar to leave", () => !/Pombo \[/.test(visible("a while later")), 14000);
    await main.invoke("set_settings", { settings: { ...(await main.invoke("get_settings")), usePc: false, customServers: [] } });
  } finally { queue.length = 0; other.kill(); server.close(); server.closeAllConnections(); }
});
await step("the installer updates the open program, which opens again with everything in place", async () => {
  const before = pids();
  assert.equal(before.length, 1);
  spawn(setup, ["/P", "/R", "/UPDATE"], { detached: true, stdio: "ignore" }).unref();
  await sleep(300);
  await main.js(`setTimeout(()=>document.querySelector('[aria-label="Close"]').click(),50)`);
  const after = await until("the new version to open", () => { const p = pids(); return p.length === 1 && p[0] !== before[0] && p; }, 90000);
  await sleep(4000);
  screen("6-updated");
  shell(`Stop-Process -Id ${after[0]} -Force`);
  await until("it to end", () => !pids().length);
  await until("its web view to end", () => fetch(`http://127.0.0.1:${PORT}/json`).then(() => false, () => true), 20000);
  await sleep(1500);
  open();
  main = await windowNamed("main", 60000);
  await main.see("Welcome to Fluffin.", 30000);
  assert.deepEqual((await main.invoke("list_memories")).map((m) => m.text), ["My name is Test"]);
  assert.equal((await main.invoke("get_settings")).hat, "wizard");
  await main.shot("7-after");
});
for (const p of pids()) shell(`Stop-Process -Id ${p} -Force`);
for (const n of ["2-home", "4-marked", "5-replaced", "5a-after", "5b-using", "5d-click", "5e-done", "5f-page", "5g-call", "5c-opened", "7-after"]) if (existsSync(join(shots, `${n}.png`))) picture(n);
console.log(results.every(Boolean) ? "All steps passed" : "Some steps failed");
process.exit(results.every(Boolean) ? 0 : 1);
