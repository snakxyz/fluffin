// A small extension for the tests, written against the protocol text and not our client.
import { createInterface } from "node:readline";
const mode = process.argv[2];
if (mode === "exit") { console.error("starting\nerror: no licence\nbye"); process.exit(3); }
const send = (m) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...m })}\n`);
const tool = (name, reads) => ({ name, title: `The ${name} tool`, description: `${name} for tests`, inputSchema: { $schema: "x", type: "object", properties: { text: { type: "string" } } }, annotations: { readOnlyHint: reads } });
const say = (text, isError) => ({ content: [{ type: "text", text }], isError });
let ready = false;
console.log("a stray line that is not JSON");
createInterface({ input: process.stdin }).on("line", (l) => {
  const { id, method, params } = JSON.parse(l);
  if (method === "initialize") return send({ id, result: { protocolVersion: params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: "fake", version: "1" } } });
  if (method === "notifications/initialized") { ready = true; return send({ id: "q1", method: "roots/list" }); }
  if (!ready) return send({ id, error: { code: -32600, message: "not initialized" } });
  if (method === "tools/list") {
    if (mode === "empty") return send({ id, result: { tools: [] } });
    return send({ id, result: params.cursor ? { tools: [tool("wait", true), tool("crash", false)] } : { tools: [tool("echo", true), tool("fail", false)], nextCursor: "2" } });
  }
  if (method !== "tools/call") return;
  if (params.name === "echo") return send({ id, result: say(`${params.arguments.text} ${process.env.FAKE_KEY}`) });
  if (params.name === "fail") return send({ id, result: say("no luck", true) });
  if (params.name === "crash") { console.error("error: boom"); process.exit(1); }
});
