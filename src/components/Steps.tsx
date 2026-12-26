// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { Check, ChevronRight, Minus, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { attempt } from "../lib/store";
import type { Step } from "../lib/types";
import { Pulse } from "./brand";
import { ChangeView } from "./ChangeView";
import { Button, cx } from "./ui";

export function Args({ json }: { json: string }) {
  let rows: [string, string][] | null = null;
  try {
    const v: unknown = JSON.parse(json);
    if (v && typeof v === "object" && !Array.isArray(v)) rows = Object.entries(v).map(([k, x]) => [k, typeof x === "string" ? x : JSON.stringify(x, null, 2)]);
  } catch { }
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
  useEffect(() => { ref.current?.scrollIntoView?.({ block: "nearest" }); }, []);
  const say = async (a: "once" | "chat" | "no") => { setBusy(true); await attempt(api.answerTool(s.id, a)); setBusy(false); };
  if (s.change)
    return (
      <section ref={ref} role="group" aria-label={`Save this change to ${s.change.path}?`} className="pop my-3 rounded-xl bg-panel px-5 py-4">
        <p className="mb-3 text-lg font-semibold tracking-tight">{s.change.before == null ? "Create this file?" : "Save this change?"}</p>
        <ChangeView change={s.change} />
        <div className="mt-4 flex flex-wrap gap-2"><Button variant="primary" disabled={busy} onClick={() => say("once")}>{s.change.before == null ? "Create file" : "Save change"}</Button><Button disabled={busy} onClick={() => say("chat")}>Allow for this task</Button><Button variant="ghost" disabled={busy} onClick={() => say("no")}>Don't save</Button></div>
      </section>
    );
  if (s.function === "run_program" || s.function === "open_file")
    return (
      <section ref={ref} role="group" aria-label={`Let Pombo do this? ${s.title}`} className="pop my-3 rounded-xl bg-panel px-5 py-4">
        <p className="text-sm text-muted">Let Pombo do this?</p>
        <p className="mt-0.5 text-lg font-semibold tracking-tight break-words">{s.title}</p>
        <p className="mt-1.5 text-sm text-muted">{s.function === "open_file" ? "It opens in the program you use for such files." : "The program runs on this PC with your rights, so it can read and change your files. Commands that download packages or run loose code always ask."}</p>
        <div className="mt-4 flex flex-wrap gap-2"><Button variant="primary" disabled={busy} onClick={() => say("once")}>Just this time</Button><Button disabled={busy} onClick={() => say("chat")}>Allow for this task</Button><Button variant="ghost" disabled={busy} onClick={() => say("no")}>Don't allow</Button></div>
      </section>
    );
  if (s.extension === "Your PC")
    return (
      <section ref={ref} role="group" aria-label={`Let Pombo do this? ${s.title}`} className="pop my-3 rounded-xl bg-panel px-5 py-4">
        <p className="text-sm text-muted">Let Pombo do this on your PC?</p>
        <p className="mt-0.5 text-lg font-semibold tracking-tight break-words">{s.title}</p>
        <p className="mt-1.5 text-sm text-muted">{s.reads ? "He sees the window in front, on this computer only unless your model runs elsewhere." : "Fluffin steps aside while he does it."} Esc stops him at any time.</p>
        <div className="mt-4 flex flex-wrap gap-2">
          <Button variant="primary" disabled={busy} onClick={() => say("once")}>Just this step</Button>
          <Button disabled={busy} onClick={() => say("chat")}>Next steps too</Button>
          <Button variant="ghost" disabled={busy} onClick={() => say("no")}>Don't allow</Button>
        </div>
      </section>
    );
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

export function StepRow({ s: given, live, message }: { s: Step; live: boolean; message: string }) {
  const [undone, setUndone] = useState(false);
  const s = undone && given.change ? { ...given, change: { ...given.change, undone } } : given;
  const undo = async () => { if (await attempt(api.undoChange(message, s.id), "Change undone")) setUndone(true); };
  const [open, setOpen] = useState(false);
  if (live && s.state === "asking") return <Ask s={s} />;
  const running = live && s.state === "running";
  return (
    <div className="appear my-2">
      <button type="button" aria-expanded={open} onClick={() => setOpen(!open)} className="group/step flex max-w-full items-center gap-2 text-left text-sm text-muted hover:text-text">
        {running ? <Pulse size={14} className="text-accent" /> : s.state === "done" ? <Check size={14} className="shrink-0 text-great" /> : s.state === "failed" ? <X size={14} className="shrink-0 text-bad" /> : <Minus size={14} className="shrink-0" />}
        <span className="truncate">{s.change ? `${s.change.before == null ? "New file" : "Change"}: ${s.change.path}` : s.extension ? `${s.extension}: ${s.title}` : s.title}{s.change?.undone ? ", undone" : s.change && s.state === "refused" ? ", not saved" : !running && WORD[s.state] && `, ${WORD[s.state]}`}</span>
        <ChevronRight size={14} className={cx("shrink-0 transition-transform", open && "rotate-90")} />
      </button>
      <div className="fold" data-open={open} inert={!open}><div>{open && <div className="mt-2 space-y-3 rounded-lg bg-panel px-4 py-3">{s.change ? <><ChangeView change={s.change} />{s.state === "done" && !s.change.undone && !live && <Button onClick={undo}>Undo this change</Button>}</> : <Args json={s.args} />}{s.result && !(s.change && s.state === "done") && <pre className="selectable max-h-72 overflow-auto border-t border-line pt-3 font-mono text-xs leading-relaxed whitespace-pre-wrap text-muted first:border-0 first:pt-0">{s.result}</pre>}</div>}</div></div>
    </div>
  );
}
