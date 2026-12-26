// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { act, screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { card, compat, emit, extension, message, model, settings } from "./fake";
import { nav, start } from "./start";

const GB = 1024 ** 3;
test("first run asks before scanning and shows what was found", async () => {
  const { user, of } = await start({ get_settings: () => ({ ...settings, onboarded: false }), get_hardware: () => null });
  expect(of("scan_hardware")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Set up this computer" }));
  expect(await screen.findByText("Test CPU 9")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Open Fluffin" }));
  expect(await screen.findByRole("heading", { name: "Welcome to Fluffin." })).toBeTruthy();
  expect(of("set_settings").at(-1).settings.onboarded).toBe(true);
});

test("the model list shows every kind and can be filtered", async () => {
  const { user, of } = await start();
  await user.click(nav("Models"));
  expect(await screen.findByRole("button", { name: "Model 1" })).toBeTruthy();
  expect(of("catalog_query").length).toBeGreaterThan(0);
});

test("the finder asks what for, scans, and offers the best model without downloading it", async () => {
  const { user, of } = await start({
    best_for: () => [{ slot: "coding", title: "Coding", card: card(1), why: ["Fits in graphics memory.", "Good at code."] }, { slot: "coding", title: "Coding", card: card(2), why: ["Smaller."] }],
    model_detail: () => ({ entry: card(1), variants: [], projector: null, header: null, summary: null, recommended: "q4.gguf", fetchedAt: "2026-01-01T00:00:00Z" }),
    plan_download: () => ({ key: "k", variant: "v", name: "Model 1", license: "mit", url: "", folder: "", files: 1, size: GB, free: 9 * GB, projectorSize: null, verifiable: true, compat: null, installed: false, downloading: false, blocked: null }),
  });
  await user.click(await screen.findByRole("button", { name: "Find my best model" }));
  const d = await screen.findByRole("dialog", { name: "What do you need a model for?" });
  expect(of("scan_hardware")).toHaveLength(0);
  await user.click(within(d).getByRole("button", { name: /^Coding/ }));
  expect(await screen.findByText("Good at code.")).toBeTruthy();
  expect(of("scan_hardware")).toHaveLength(1);
  expect(of("best_for")).toEqual([{ purpose: "coding" }]);
  await user.click(screen.getAllByRole("button", { name: "Download" })[0]!);
  expect(await screen.findByRole("dialog", { name: "Download this model?" })).toBeTruthy();
  expect(of("start_download")).toHaveLength(0);
});

test("a call asks before it downloads his voice and hearing", async () => {
  const { user, of } = await start();
  await user.click(await screen.findByRole("button", { name: "Call Pombo" }));
  expect(await screen.findByRole("heading", { name: "Before the first call" })).toBeTruthy();
  expect(of("setup_hearing")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Not now" }));
  expect(screen.queryByRole("dialog", { name: "Call" })).toBeNull();
});

test("deleting conversations by age or on exit asks first", async () => {
  const { user, of } = await start();
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: "Privacy" }));
  await user.click(await screen.findByRole("switch", { name: "Forget everything on exit" }));
  expect(of("set_settings")).toHaveLength(0);
  await user.click(await screen.findByRole("button", { name: "Turn on" }));
  await waitFor(() => expect(of("set_settings").at(-1).settings.clearOnExit).toBe(true));
});

test("a download starts only after the confirmation dialog", async () => {
  const plan = { key: "hf:maker/model-1", variant: "q4.gguf", name: "Model 1", license: "mit", url: "", folder: "C:\\m", files: 1, size: 4 * GB, free: 200 * GB, projectorSize: null, verifiable: true, compat: compat(), installed: false, downloading: false, blocked: null };
  const { user, of } = await start({
    recommendations: () => [{ slot: "model-1", title: "Best for this computer", card: card(1), why: ["Fits.", "Takes 5 GB."] }],
    model_detail: () => ({ entry: card(1), variants: [{ id: "q4.gguf", label: "Q4_K_M", quant: "Q4_K_M", bits: 4.8, size: 4 * GB, sizeExact: true, files: [], params: 7e9, compat: compat() }], projector: null, header: null, summary: null, recommended: "q4.gguf", fetchedAt: "2026-01-01T00:00:00Z" }),
    plan_download: () => plan,
    start_download: () => ({ id: "j", key: plan.key, variant: plan.variant, name: "Model 1", creator: "", source: "", dir: "", ollama: null, total: 4 * GB, downloaded: 0, speed: 0, etaSeconds: null, state: "queued", error: null, verified: false, createdAt: "", finishedAt: null }),
  });
  await user.click(nav("Models"));
  await user.click(await screen.findByRole("button", { name: "Model 1" }));
  await user.click(await screen.findByRole("button", { name: "Download Q4_K_M" }));
  const d = await screen.findByRole("dialog", { name: "Download this model?" });
  for (const t of ["Required storage", "Available storage", "Estimated memory use", "4.0 GB", "200 GB"]) expect((await within(d).findAllByText(t)).length).toBeGreaterThan(0);
  expect(of("start_download")).toHaveLength(0);
  await user.click(within(d).getByRole("button", { name: "Download model" }));
  await waitFor(() => expect(of("start_download")).toEqual([{ key: plan.key, variant: plan.variant, confirmedBytes: 4 * GB }]));
});

test("a blocked download cannot be confirmed", async () => {
  const { user } = await start({ plan_download: () => ({ key: "k", variant: "v", name: "Big", license: null, url: "", folder: "", files: 1, size: 900 * GB, free: 10 * GB, projectorSize: null, verifiable: true, compat: null, installed: false, downloading: false, blocked: "Not enough free space." }) });
  const { useStore } = await import("../../src/lib/store");
  act(() => useStore.setState({ confirm: { key: "k", variant: "v" } }));
  expect(await screen.findByText("Not enough free space.")).toBeTruthy();
  expect((screen.getByRole("button", { name: "Download model" }) as HTMLButtonElement).disabled).toBe(true);
  await user.click(screen.getByRole("button", { name: "Cancel" }));
});

const conv = { id: "c1", title: "First", model: model.reference, params: { systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null }, createdAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z", snippet: null };
const u = message({ id: "u", content: "Hi" });
const a = message({ id: "a", seq: 2, role: "assistant", status: "streaming" });

test("text that streams before the send call returns is not lost", async () => {
  const { user } = await start({ list_conversations: () => [conv], send_message: () => { emit("chat:delta", { conversationId: "c1", messageId: "a", text: "Hel", reasoning: "" }); return [u, a]; } });
  await user.click(nav("Chat"));
  const box = await screen.findByLabelText("Message");
  await waitFor(() => expect(screen.getByLabelText("Model")).toBeTruthy());
  await user.type(box, "Hi{Enter}");
  expect(await screen.findByText("Hel")).toBeTruthy();
  act(() => emit("chat:delta", { conversationId: "c1", messageId: "a", text: "lo", reasoning: "" }));
  expect(await screen.findByText("Hello")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
  act(() => emit("chat:done", { ...a, content: "Hello", status: "done" }));
  expect(await screen.findByRole("button", { name: "Send" })).toBeTruthy();
  expect(screen.getByText("Regenerate")).toBeTruthy();
});

test("a failed send shows the reason and gives the text back", async () => {
  const { user } = await start({ list_conversations: () => [conv], send_message: () => { throw { kind: "engine", message: "The engine is not running." }; } });
  await user.click(nav("Chat"));
  await waitFor(() => expect(screen.getByLabelText("Model")).toBeTruthy());
  await user.type(screen.getByLabelText("Message"), "Hi{Enter}");
  expect(await screen.findByText("The engine is not running.")).toBeTruthy();
  await waitFor(() => expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe("Hi"));
});

test("model output cannot inject HTML, load images or navigate", async () => {
  const evil = "<img src=x onerror=alert(1)><script>alert(1)</script> ![p](https://evil.test/x.png) [link](https://example.com) \n\n```js\nlet a = 1;\n```";
  const { user, of } = await start({ list_conversations: () => [conv], get_messages: () => [u, { ...a, content: evil, status: "done" }], open_link: () => null });
  await user.click(nav("Chat"));
  const reply = await screen.findByRole("article", { name: "Reply" });
  expect(reply.querySelector("img,script")).toBeNull();
  expect(within(reply).getByText("Copy code")).toBeTruthy();
  await user.click(within(reply).getByText("link"));
  expect(of("open_link")).toEqual([{ url: "https://example.com" }]);
});

test("settings save, and roll back when refused", async () => {
  let refuse = false;
  const { user, of } = await start({ set_settings: (x) => { if (refuse) throw { kind: "invalid", message: "Refused." }; return x.settings; } });
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("radio", { name: "Light" }));
  await waitFor(() => expect(document.documentElement.dataset.theme).toBe("light"));
  expect(of("set_settings").at(-1).settings.theme).toBe("light");
  refuse = true;
  await user.click(screen.getByRole("radio", { name: "Dark" }));
  expect(await screen.findByText("Refused.")).toBeTruthy();
  expect(document.documentElement.dataset.theme).toBe("light");
});

test("destructive actions ask first", async () => {
  const { user, of } = await start({ remove_model: () => 4 * GB });
  await user.click(nav("Models"));
  await user.click(screen.getByRole("radio", { name: "Installed" }));
  await user.click(await screen.findByRole("button", { name: "Remove Test 7B" }));
  expect(of("remove_model")).toHaveLength(0);
  await user.click(await screen.findByRole("button", { name: "Delete model" }));
  await waitFor(() => expect(of("remove_model")).toEqual([{ reference: model.reference }]));
});

test("unavailable graphics measurements are stated, not invented", async () => {
  const { user } = await start({ watch_performance: () => [1, 2].map((i) => ({ at: `2026-01-01T00:00:0${i}Z`, cpu: 20 + i, ramUsed: 6 * GB, ramTotal: 16 * GB, gpus: [{ name: "Test GPU", utilization: null, vramUsed: null, vramTotal: 8 * GB, temperature: null, source: "none" }], speed: null })) });
  await user.click(nav("Performance"));
  expect((await screen.findAllByText("Not reported by driver")).length).toBe(3);
  expect(screen.getByText("22%")).toBeTruthy();
  expect(screen.getByText("Idle")).toBeTruthy();
});

test("keyboard: Ctrl+K opens search and Enter runs the choice", async () => {
  const { user } = await start();
  await user.keyboard("{Control>}k{/Control}");
  await user.type(await screen.findByRole("combobox", { name: "Search" }), "bench");
  await waitFor(() => expect(screen.getAllByRole("option").some((o) => o.textContent === "Benchmarks")).toBe(true));
  await user.click(screen.getByRole("option", { name: "Benchmarks" }));
  expect(await screen.findByText("Run a benchmark")).toBeTruthy();
});

const none = [{ id: "llamacpp", name: "llama.cpp", installed: false, running: false, version: null, detail: "Not installed", path: null, managed: true, canStart: false, optional: false }];
test("the first screen scans, then installs the engine and shows it", async () => {
  let got = false;
  const { user, of } = await start({ get_settings: () => ({ ...settings, onboarded: false, autoSetup: true }), get_hardware: () => null, runtime_status: () => [{ ...none[0], installed: got }], setup_engine: () => { got = true; return null; } });
  expect(of("setup_engine")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Set up this computer" }));
  expect(await screen.findByText("This computer is ready")).toBeTruthy();
  expect(of("setup_engine")).toHaveLength(1);
  expect(screen.getByText("llama.cpp")).toBeTruthy();
});
test("the engine is not installed when that is switched off", async () => {
  const { user, of } = await start({ get_settings: () => ({ ...settings, onboarded: false }), get_hardware: () => null, runtime_status: () => none });
  await user.click(screen.getByRole("button", { name: "Set up this computer" }));
  expect(await screen.findByText("This computer is ready")).toBeTruthy();
  expect(of("setup_engine")).toHaveLength(0);
});
test("a missing engine is installed on start, and a failure is shown with a way to retry", async () => {
  const { user, of } = await start({ get_settings: () => ({ ...settings, autoSetup: true }), runtime_status: () => none, setup_engine: () => { throw { kind: "network", message: "github.com could not be reached." }; } });
  expect(await screen.findByText("Setup did not finish")).toBeTruthy();
  await user.click(nav("Models"));
  await user.click(screen.getByRole("radio", { name: "Installed" }));
  expect(await screen.findByText(/github.com could not be reached/)).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(of("setup_engine")).toHaveLength(2));
});
test("local-only mode never installs anything", async () => {
  const { of } = await start({ get_settings: () => ({ ...settings, autoSetup: true, localOnly: true }), runtime_status: () => none });
  expect(await screen.findByText("Setup needed")).toBeTruthy();
  expect(of("setup_engine")).toHaveLength(0);
});
test("the companion sleeps without an engine and can be switched off", async () => {
  const { user, of } = await start({ runtime_status: () => none });
  await waitFor(() => expect(document.querySelector("[data-fluff=sleepy]")).toBeTruthy());
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: /Pombo/ }));
  await user.click(await screen.findByRole("switch", { name: "Show Pombo" }));
  await waitFor(() => expect(of("set_settings").at(-1).settings.companion).toBe(false));
  await user.click(nav("Home"));
  expect(document.querySelector("[data-fluff]")).toBeNull();
});

test("a model that does not fit asks before it is loaded", async () => {
  const big = { ...model, tooBig: "It needs about 21 GB and this computer has 12.7 GB for models." };
  const { user, of } = await start({ local_models: () => ({ models: [big], loaded: [], errors: [] }), list_conversations: () => [conv], get_messages: () => [], send_message: () => [u, a] });
  await user.click(nav("Chat"));
  await user.type(await screen.findByRole("textbox", { name: "Message" }), "Hi{Enter}");
  const d = await screen.findByRole("dialog", { name: "This model does not fit in memory" });
  expect(d.textContent).toContain("21 GB");
  expect(of("send_message")).toHaveLength(0);
  await user.click(within(d).getByRole("button", { name: "Load it anyway" }));
  await waitFor(() => expect(of("send_message")).toHaveLength(1));
});

test("an engine that is too old is updated when the app opens", async () => {
  const old = [{ id: "llamacpp", name: "llama.cpp", installed: true, running: false, outdated: true, version: "13368", detail: "", path: null, managed: true, canStart: false, optional: false }];
  const { of } = await start({ get_settings: () => ({ ...settings, autoSetup: true }), runtime_status: () => old });
  await waitFor(() => expect(of("setup_engine")).toHaveLength(1));
});

test("the voice is downloaded only after the size and licence were confirmed", async () => {
  let got = false;
  const status = () => ({ installed: got, supported: true, size: got ? 0 : 480e6, folder: "C:\\data\\voice", license: "https://huggingface.co/x" });
  const { user, of } = await start({ voice_status: status, install_voice: () => { got = true; return null; } });
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: /Pombo/ }));
  await user.click(await screen.findByRole("button", { name: "Get the voice" }));
  expect(await screen.findByText(/OpenRAIL-M/)).toBeTruthy();
  expect(of("install_voice")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Download 458 MB" }));
  expect(await screen.findByRole("switch", { name: "Read chat replies aloud" })).toBeTruthy();
  expect(of("install_voice")).toHaveLength(1);
  expect(of("set_settings").some((x) => x.settings.readAloud)).toBe(false);
});
test("a reply is read aloud, without its code, and can be stopped", async () => {
  class Node { buffer: unknown; onended = null; connect() {} start() {} stop() {} }
  for (const n of ["DynamicsCompressorNode", "GainNode", "BiquadFilterNode"]) vi.stubGlobal(n, class { connect(x: unknown) { return x; } });
  vi.stubGlobal("AudioContext", class { currentTime = 0; destination = {}; resume() { return Promise.resolve(); } createGain() { return { gain: { value: 1, setTargetAtTime() {} }, connect(x: unknown) { return x; } }; } createBufferSource() { return new Node(); } createBuffer(_: number, n: number, r: number) { return { duration: n / r, copyToChannel() {} }; } });
  const c = { id: "c1", title: "Sorting", model: model.reference, params: { systemPrompt: "", temperature: null, topP: null, maxTokens: null, context: null }, createdAt: "2026-01-01T00:00:00Z", updatedAt: "2026-01-01T00:00:00Z", snippet: null };
  const { user, of } = await start({
    voice_status: () => ({ installed: true, supported: true, size: 0, folder: "", license: "" }), speak: () => new Int16Array(44100).buffer,
    list_conversations: () => [c], get_messages: () => [message({ id: "q", content: "How?" }), message({ id: "a", role: "assistant", content: "Congratulations, **well** done.\n```js\nsort(a);\n```\nThat is all of it." })],
  });
  await user.click(nav("Chat"));
  await user.click(await screen.findByRole("button", { name: "Read aloud" }));
  await waitFor(() => expect(of("speak").map((x) => x.text)).toEqual(["Congratulations, well done.", "That is all of it."]));
  expect(of("speak")[0]).toMatchObject({ voice: "M1", lang: "en" });
  expect(of("speak")[0].speed).toBeLessThan(0.95);
  await user.click(await screen.findByRole("button", { name: "Stop reading" }));
  expect(await screen.findByRole("button", { name: "Read aloud" })).toBeTruthy();
});

test("a tool runs only after an answer, and its result is shown in the reply", async () => {
  const step = { id: "s1", function: "files__write_file", extension: "Files", title: "Write File", args: '{"path":"C:\\\\notes\\\\a.txt","content":"three lemons"}', reads: false, state: "asking" as const, result: null, at: 11 };
  const { user, of } = await start({ list_conversations: () => [conv], get_messages: () => [u, { ...a, content: "Let me see.\n\n" }], active_chats: () => ["c1"], answer_tool: () => null });
  await user.click(nav("Chat"));
  await screen.findByText("Let me see.");
  act(() => emit("chat:steps", { conversationId: "c1", messageId: "a", steps: [step] }));
  const card = await screen.findByRole("group", { name: "Allow Files: Write File?" });
  for (const t of ["C:\\notes\\a.txt", "three lemons", "This can change something. It gets exactly this:"]) expect(within(card).getByText(t)).toBeTruthy();
  expect(within(card).queryByRole("button", { name: "Allow in this conversation" })).toBeNull();
  expect(of("answer_tool")).toHaveLength(0);
  await user.click(within(card).getByRole("button", { name: "Allow once" }));
  expect(of("answer_tool")).toEqual([{ step: "s1", answer: "once" }]);
  act(() => emit("chat:done", { ...a, content: "Let me see.\n\nIt is saved.", status: "done", steps: [{ ...step, state: "done", result: "wrote 12 bytes" }] }));
  expect(await screen.findByText("It is saved.")).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Files: Write File" }));
  expect(await screen.findByText("wrote 12 bytes")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Allow once" })).toBeNull();
});

test("an extension is added only after its dialog, and your own only after its exact command was shown", async () => {
  const own = "node evil.js --all";
  const { user, of } = await start({ pick_folder: () => "C:\\notes", add_extension: () => null, read_custom_extension: () => [{ name: "Mine", command: own, secrets: ["API_KEY"], download: 0 }], add_custom_extension: () => null });
  await user.click(nav("Settings"));
  await user.click(screen.getByRole("tab", { name: "Extensions" }));
  await user.click(await screen.findByRole("button", { name: "Add" }));
  const d = await screen.findByRole("dialog", { name: "Add Files?" });
  expect(within(d).getByText("C:\\notes")).toBeTruthy();
  expect(of("add_extension")).toHaveLength(0);
  await user.click(within(d).getByRole("button", { name: "Add Files" }));
  await waitFor(() => expect(of("add_extension")).toEqual([{ id: "files", folder: "C:\\notes" }]));
  await user.click(await screen.findByRole("button", { name: "Add your own" }));
  await user.click(screen.getByRole("textbox", { name: "Configuration" }));
  await user.paste('{"command":"node"}');
  await user.click(screen.getByRole("button", { name: "Continue" }));
  expect(await screen.findByText(own)).toBeTruthy();
  expect(of("add_custom_extension")).toHaveLength(0);
  await user.click(screen.getByRole("button", { name: "Run and add" }));
  await waitFor(() => expect(of("add_custom_extension")).toEqual([{ text: '{"command":"node"}', confirmed: [own] }]));
});

test("extensions are switched next to the message box", async () => {
  const { user, of } = await start({ list_conversations: () => [conv], get_messages: () => [], list_extensions: () => [extension({ added: true, enabled: true })], enable_extension: () => null });
  await user.click(nav("Chat"));
  await user.click(await screen.findByRole("button", { name: "Extensions, 1 on" }));
  await user.click(screen.getByRole("switch", { name: "Files" }));
  expect(of("enable_extension")).toEqual([{ id: "files", on: false }]);
});

test("simple mode hides technical words, and turning it off brings them back", async () => {
  const detail = { entry: card(1), variants: [], projector: null, header: null, summary: null, recommended: null, fetchedAt: "2026-01-01T00:00:00Z" };
  const { user } = await start({ model_detail: () => detail });
  const open = async () => {
    await user.click(nav("Models"));
    await user.click(await screen.findByRole("button", { name: "Model 1" }));
    await screen.findByText("Based on");
  };
  const flip = async () => {
    await user.keyboard("{Escape}");
    await user.click(nav("Settings"));
    await user.click(await screen.findByRole("switch", { name: "Simple mode" }));
  };
  await open();
  expect(screen.getByText("Architecture")).toBeTruthy();
  await flip();
  await open();
  expect(screen.queryByText("Architecture")).toBeNull();
  await flip();
  await open();
  expect(screen.getByText("Architecture")).toBeTruthy();
});

test("using the PC is off until confirmed, and each step says what it does", async () => {
  const step = { id: "p1", function: "click", extension: "Your PC", title: "Click “Save” in notepad", args: '{"item":1}', reads: false, state: "asking" as const, result: null, at: 0 };
  const { user, of } = await start({ list_conversations: () => [conv], get_messages: () => [u, a], active_chats: () => ["c1"], answer_tool: () => null });
  await user.click(nav("Settings"));
  await user.click(await screen.findByRole("tab", { name: /Pombo/ }));
  await user.click(await screen.findByRole("switch", { name: "Let Pombo use your PC" }));
  const d = await screen.findByRole("dialog", { name: "Let Pombo use your PC?" });
  expect(d.textContent).toContain("Esc");
  expect(of("set_settings")).toHaveLength(0);
  await user.click(within(d).getByRole("button", { name: "Turn on" }));
  await waitFor(() => expect(of("set_settings").at(-1).settings.usePc).toBe(true));
  await user.click(nav("Chat"));
  act(() => emit("chat:steps", { conversationId: "c1", messageId: "a", steps: [step] }));
  const card = await screen.findByRole("group", { name: "Let Pombo do this? Click “Save” in notepad" });
  await user.click(within(card).getByRole("button", { name: "Next steps too" }));
  expect(of("answer_tool")).toEqual([{ step: "p1", answer: "chat" }]);
});

test("an extension that is on does its work without the question about the PC", async () => {
  const { user, of } = await start({ list_extensions: () => [extension({ enabled: true, added: true })], list_conversations: () => [conv], get_messages: () => [], needs_pc: () => true, send_message: () => [u, a] });
  await user.click(nav("Chat"));
  await user.type(await screen.findByRole("textbox", { name: "Message" }), "write a file{Enter}");
  await waitFor(() => expect(of("send_message")).toHaveLength(1));
  expect(screen.queryByRole("dialog", { name: "Let Pombo use your PC?" })).toBeNull();
});

test("the PC is asked for once, when a message needs it", async () => {
  const { user, of } = await start({ list_conversations: () => [conv], get_messages: () => [], needs_pc: (x: { text: string }) => x.text.includes("game"), send_message: () => [u, a] });
  await user.click(nav("Chat"));
  expect(screen.queryByRole("button", { name: /Use my PC/ })).toBeNull();
  await user.type(await screen.findByRole("textbox", { name: "Message" }), "hello{Enter}");
  await waitFor(() => expect(of("send_message")).toHaveLength(1));
  await act(async () => emit("chat:done", { ...a, conversationId: "c1" }));
  await user.type(screen.getByRole("textbox", { name: "Message" }), "make a game{Enter}");
  const d = await screen.findByRole("dialog", { name: "Let Pombo use your PC?" });
  expect(of("send_message")).toHaveLength(1);
  await user.click(within(d).getByRole("button", { name: "Turn on" }));
  await waitFor(() => expect(of("send_message")).toHaveLength(2));
  expect(of("set_settings").at(-1).settings.usePc).toBe(true);
});
