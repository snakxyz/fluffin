import { Check, ChevronRight, Minus, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { attempt } from "../lib/store";
import type { Step } from "../lib/types";
import { Pulse } from "./brand";
import { Button, cx } from "./ui";

/** What the model wants to pass on, in full: the person decides by reading this. */
export function Args({ json }: { json: string }) {
  let rows: [string, string][] | null = null;
  try {
    const v: unknown = JSON.parse(json);
    if (v && typeof v === "object" && !Array.isArray(v)) rows = Object.entries(v).map(([k, x]) => [k, typeof x === "string" ? x : JSON.stringify(x, null, 2)]);
  } catch { /* shown as it is */ }
  if (rows && !rows.length) return null;
  return (
    <dl className="selectable max-h-64 space-y-2 overflow-y-auto text-sm">
      {rows ? rows.map(([k, v]) => <div key={k}><dt className="text-muted">{k}</dt><dd className="break-words whitespace-pre-wrap">{v}</dd></div>) : <pre className="font-mono text-xs whitespace-pre-wrap">{json}</pre>}
    </dl>
  );
}

function Ask({ s }: { s: Step }) {
  const [busy, setBusy] = useState(false);
  const ref = useRef<HTMLElement>(null);
  useEffect(() => { ref.current?.scrollIntoView?.({ block: "nearest" }); }, []); // newer browsers return a promise, which is not a cleanup
  const say = async (a: "once" | "chat" | "no") => { setBusy(true); await attempt(api.answerTool(s.id, a)); setBusy(false); };
  return (
    <section ref={ref} role="group" aria-label={`Allow ${s.extension}: ${s.title}?`} className="pop my-3 rounded-xl bg-panel px-5 py-4">
      <p className="text-lg font-semibold tracking-tight">Allow {s.extension}: {s.title}?</p>
      <p className="mt-0.5 mb-3 text-sm text-muted">{s.reads ? "The extension says this only reads." : "This can change something."} It gets exactly this:</p>
      <Args json={s.args} />
      <div className="mt-4 flex flex-wrap gap-2">
        <Button variant="primary" disabled={busy} onClick={() => say("once")}>Allow once</Button>
        {s.reads && <Button disabled={busy} onClick={() => say("chat")}>Allow in this conversation</Button>}
        <Button variant="ghost" disabled={busy} onClick={() => say("no")}>Don't allow</Button>
      </div>
    </section>
  );
}

const WORD: Record<Step["state"], string> = { asking: "stopped", running: "stopped", done: "", failed: "failed", refused: "not allowed", stopped: "stopped" };

export function StepRow({ s, live }: { s: Step; live: boolean }) {
  const [open, setOpen] = useState(false);
  if (live && s.state === "asking") return <Ask s={s} />;
  const running = live && s.state === "running";
  return (
    <div className="appear my-2">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="group/step flex max-w-full items-center gap-2 text-left text-sm text-muted hover:text-text">
        {running ? <Pulse size={14} className="text-accent" /> : s.state === "done" ? <Check size={14} className="shrink-0 text-great" /> : s.state === "failed" ? <X size={14} className="shrink-0 text-bad" /> : <Minus size={14} className="shrink-0" />}
        <span className="truncate">{s.extension ? `${s.extension}: ${s.title}` : s.title}{!running && WORD[s.state] && `, ${WORD[s.state]}`}</span>
        <ChevronRight size={14} className={cx("shrink-0 transition-transform", open && "rotate-90")} />
      </button>
      <div className="fold" data-open={open} inert={!open}><div>{open && <div className="mt-2 space-y-3 rounded-lg bg-panel px-4 py-3"><Args json={s.args} />{s.result && <pre className="selectable max-h-72 overflow-auto border-t border-line pt-3 font-mono text-xs leading-relaxed whitespace-pre-wrap text-muted first:border-0 first:pt-0">{s.result}</pre>}</div>}</div></div>
    </div>
  );
}
