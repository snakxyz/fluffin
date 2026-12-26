import { listen } from "@tauri-apps/api/event";
import { PanelsTopLeft, Square, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Companion } from "../components/Companion";
import { Button, IconButton, cx } from "../components/ui";
import { api } from "../lib/api";
import type { Message, Step } from "../lib/types";

const REST = 7000, BARS = [0.55, 0.85, 1, 0.75, 0.5];
const short = (t: string) => t.replace(/[*_`#>]/g, "").replace(/\s+/g, " ").trim();

function Level() {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const off = listen<number>("ear:level", ({ payload }) => ref.current?.style.setProperty("--l", String(payload)));
    return () => void off.then((f) => f());
  }, []);
  return <span ref={ref} aria-hidden className="flex h-9 items-center gap-1">{BARS.map((b, i) => <i key={i} className="h-full w-1 origin-center rounded-full bg-accent transition-transform duration-75" style={{ transform: `scaleY(calc(0.14 + var(--l, 0) * ${b * 0.86}))` }} />)}</span>;
}

export function Ear() {
  const [state, setState] = useState<string | null>(null);
  const [steps, setSteps] = useState<Step[]>([]);
  const [reply, setReply] = useState("");
  const [busy, setBusy] = useState(false);
  const [over, setOver] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const now = useRef<string | null>(null);
  useEffect(() => {
    const change = (s: string | null) => {
      if (s === "using") { setSteps([]); setReply(""); }
      now.current = s;
      setOver(false);
      setState(s);
    };
    const offs = [
      listen<string>("ear:state", ({ payload }) => change(payload)),
      listen<{ steps: Step[] }>("chat:steps", ({ payload }) => { const mine = payload.steps.filter((s) => s.extension === "Your PC"); if (mine.length) { setBusy(false); setSteps(mine); } }),
      listen<Message>("chat:done", ({ payload: m }) => { if (m.steps.some((s) => s.extension === "Your PC")) { setSteps(m.steps.filter((s) => s.extension === "Your PC")); setReply(short(m.content || (m.status.startsWith("error: ") ? m.status.slice(7) : ""))); } }),
    ];
    void api.earState().then((s) => { if (!now.current && s) { now.current = s; setState(s); } }).catch(() => {});
    return () => offs.forEach((o) => void o.then((f) => f()));
  }, []);
  useLayoutEffect(() => {
    const b = box.current;
    if (!b) return;
    let last = 0;
    const watch = new ResizeObserver(() => { const h = Math.ceil(b.offsetHeight) + 2; if (h !== last) { last = h; void api.earHeight(h).catch(() => {}); } });
    watch.observe(b);
    return () => watch.disconnect();
  }, []);
  const using = state === "using", ended = state === "done" || state === "stopped";
  useEffect(() => {
    if (!ended || over) return;
    const t = setTimeout(() => void api.showEar(null).catch(() => {}), REST);
    return () => clearTimeout(t);
  }, [ended, over, reply]);

  const step = steps.at(-1), asks = using && step?.state === "asking";
  const bad = !!state?.startsWith("!");
  const title = bad ? "That did not work" : state === "listening" ? "Listening" : state === "writing" ? "Writing it down"
    : state === "stopped" ? "Stopped" : state === "done" ? (step?.state === "failed" ? "That did not work" : "Done")
    : asks ? step.title : step?.state === "running" ? step.title : "Thinking about the next step";
  const hint = bad ? state!.slice(1) : state === "listening" ? "Let go of the keys and it is typed" : state === "writing" ? "Turning your words into text"
    : state === "stopped" ? "Pombo does nothing more on your PC" : state === "done" ? (reply && reply !== "Done." ? reply : step?.title ?? "") : asks ? "May he do this?" : "Press Esc or move your mouse to stop him";
  const answer = (a: "once" | "chat" | "no") => { setBusy(true); void api.answerTool(step!.id, a).catch(() => setBusy(false)); };
  return (
    <div className="h-full overflow-hidden border border-line bg-panel" onPointerMove={() => setOver(true)} onPointerLeave={() => setOver(false)}>
      <div ref={box} role="status">
        <div className="flex h-[86px] items-center gap-2 pr-4 pl-2">
          <Companion size={78} live={using && !asks} typing={asks || state === "listening"} trouble={bad || state === "stopped"} reply={state === "done" ? "Great, all done!" : undefined} />
          <div className="relative min-w-0 flex-1">
            <AnimatePresence mode="wait" initial={false}>
              <motion.p key={title} initial={{ opacity: 0, y: 7 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -7 }} transition={{ duration: 0.16, ease: "easeOut" }} className={cx("font-semibold tracking-tight", asks ? "line-clamp-2 break-words" : "truncate")}>{title}</motion.p>
            </AnimatePresence>
            <p className="line-clamp-2 text-xs leading-snug break-words text-muted">{hint}</p>
          </div>
          {state === "listening" && <Level />}
          {using && <Button variant="primary" onClick={() => void api.stopPc().catch(() => {})}><Square size={13} fill="currentColor" />Stop</Button>}
          {ended && <><IconButton label="Open Fluffin" onClick={() => void api.showMain().catch(() => {})}><PanelsTopLeft size={17} /></IconButton><IconButton label="Close" onClick={() => void api.showEar(null).catch(() => {})}><X size={17} /></IconButton></>}
        </div>
        {asks && (
          <div role="group" aria-label="May Pombo do this?" className="flex gap-2 px-4 pb-4">
            <Button variant="primary" disabled={busy} onClick={() => answer("once")}>Just this step</Button>
            <Button disabled={busy} onClick={() => answer("chat")}>Next steps too</Button>
            <Button variant="ghost" disabled={busy} onClick={() => answer("no")}>Don't allow</Button>
          </div>
        )}
      </div>
    </div>
  );
}
