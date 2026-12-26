// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { listen } from "@tauri-apps/api/event";
import { Check, PanelsTopLeft, PhoneOff, Square, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Companion } from "../components/Companion";
import { Button, cx } from "../components/ui";
import { FILES, PC } from "../lib/answer";
import { api } from "../lib/api";
import { fit, loop, still } from "../lib/paint";
import type { Message, Step } from "../lib/types";

const REST = 6000, POMBO = 116, LIFT = 46, FLOOR = 26, BARS = 21;
const MOVE = { type: "spring", stiffness: 430, damping: 34, mass: 0.9 } as const;
const short = (t: string) => t.replace(/[*_`#>]/g, "").replace(/\s+/g, " ").trim();
const CALL: Record<string, string> = { connecting: "Connecting", listening: "Listening", hearing: "I hear you", thinking: "Thinking", talking: "Talking", asking: "Say yes or no", working: "Working on it" };

function Wave({ className }: { className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = canvas.current!;
    let want = 0, now = 0, carry = 0;
    const past: number[] = Array(64).fill(0);
    const off = listen<number>("ear:level", ({ payload }) => { want = payload; });
    const l = loop((dt, t) => {
      now += (want - now) * (1 - Math.exp(-dt / 45));
      want *= Math.exp(-dt / 260);
      for (carry += dt; carry >= 8; carry -= 8) { past.pop(); past.unshift(now); }
      const f = fit(c);
      if (!f) return !still();
      const { g, w, h } = f, gap = w / BARS;
      g.clearRect(0, 0, w, h);
      g.fillStyle = getComputedStyle(c).color;
      for (let i = 0; i < BARS; i++) {
        const far = Math.abs(i - (BARS - 1) / 2), part = 1 - far / (BARS / 2);
        const breath = 0.5 + 0.5 * Math.sin(t / 420 - far * 0.55);
        const tall = 4 + breath * 3 * part + past[Math.round(far * 4)]! * (h - 8) * (0.3 + 0.7 * part) * (0.72 + 0.28 * Math.sin(t / 90 + i * 1.9));
        g.globalAlpha = 0.45 + 0.55 * part;
        g.beginPath();
        g.roundRect(i * gap + gap / 2 - 1.5, (h - tall) / 2, 3, tall, 1.5);
        g.fill();
      }
      return !still();
    });
    l.wake();
    return () => { l.stop(); void off.then((f) => f()); };
  }, []);
  return <canvas ref={canvas} aria-hidden className={cx("block h-10 w-36 shrink-0 text-accent", className)} />;
}

function Round({ label, tone, onClick, children }: { label: string; tone?: "stop" | "end"; onClick: () => void; children: ReactNode }) {
  return <button type="button" aria-label={label} onClick={onClick} className={cx("flex size-10 shrink-0 items-center justify-center rounded-full transition-[background-color,transform] duration-150 active:scale-90", tone === "stop" ? "bg-text text-bg hover:bg-muted" : tone === "end" ? "bg-[#d9483b] text-[#fff] hover:bg-[#c43b2f]" : "text-muted hover:bg-raised hover:text-text")}>{children}</button>;
}

function Lines({ title, hint, wide, steps = 0 }: { title: string; hint?: string; wide?: boolean; steps?: number }) {
  return (
    <div className={cx("min-w-0", wide ? "w-[330px]" : "max-w-[300px]")}>
      <AnimatePresence mode="popLayout" initial={false}>
        <motion.p key={title} initial={{ opacity: 0, y: 14 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0, y: -14 }} transition={{ duration: 0.22, ease: [0.22, 0.8, 0.24, 1] }} className={cx("text-[0.9375rem] leading-tight font-semibold tracking-tight", wide ? "line-clamp-2 break-words" : "truncate")}>{title}</motion.p>
      </AnimatePresence>
      <p className="mt-0.5 flex items-center gap-2 text-xs leading-snug text-muted">
        {steps > 1 && <span aria-hidden className="flex shrink-0 gap-1">{Array.from({ length: Math.min(steps, 8) }, (_, i) => <i key={i} className={cx("pop size-1.5 rounded-full", i === Math.min(steps, 8) - 1 ? "bg-accent" : "bg-faint/60")} />)}</span>}
        {hint && <span className="line-clamp-2 break-words">{hint}</span>}
      </p>
    </div>
  );
}

export function Ear() {
  const [state, setState] = useState<string | null>(null);
  const [steps, setSteps] = useState<Step[]>([]);
  const [reply, setReply] = useState("");
  const [busy, setBusy] = useState(false);
  const [over, setOver] = useState(false);
  const [size, setSize] = useState({ w: 210, h: 62 });
  const [rolled, setRolled] = useState(false);
  const inner = useRef<HTMLDivElement>(null);
  const now = useRef<string | null>(null);
  useEffect(() => {
    const change = (s: string) => {
      if (s === "using" && now.current !== "using") { setSteps([]); setReply(""); }
      now.current = s || null;
      setOver(false);
      setState(s || null);
    };
    const mine = (all: Step[]) => (all.some((s) => s.extension === PC) ? all.filter((s) => s.extension === PC || s.extension === FILES) : []);
    const offs = [
      listen<string>("ear:state", ({ payload }) => change(payload)),
      listen<{ steps: Step[] }>("chat:steps", ({ payload }) => { const m = mine(payload.steps); if (m.length) { setBusy(false); setSteps(m); } }),
      listen<Message>("chat:done", ({ payload: m }) => { const all = mine(m.steps); if (all.length) { setSteps(all); setReply(short(m.content || (m.status.startsWith("error: ") ? m.status.slice(7) : ""))); } }),
    ];
    void api.earState().then((s) => { if (!now.current && s) { now.current = s; setState(s); } }).catch(() => {});
    return () => offs.forEach((o) => void o.then((f) => f()));
  }, []);

  const shown = !!state, using = state === "using", ended = state === "done" || state === "stopped", call = state?.startsWith("call-") ? state.slice(5) : null;
  const leave = () => { setState(null); now.current = null; void api.showEar(null).catch(() => {}); };
  useEffect(() => {
    if (!ended || over) return;
    const t = setTimeout(leave, REST);
    return () => clearTimeout(t);
  }, [ended, over, reply]);
  useLayoutEffect(() => {
    const e = inner.current;
    if (!e) return;
    const read = () => setSize((s) => { const w = e.offsetWidth, h = e.offsetHeight; return !w || (s.w === w && s.h === h) ? s : { w, h }; });
    read();
    const watch = new ResizeObserver(read);
    watch.observe(e);
    return () => watch.disconnect();
  }, [shown]);
  useEffect(() => {
    if (shown) void api.earShape([(innerWidth - size.w) / 2, innerHeight - FLOOR - size.h - LIFT, size.w, size.h + LIFT]).catch(() => {});
  }, [shown, size]);

  useEffect(() => { if (!shown) return setRolled(false); const t = setTimeout(() => setRolled(true), still() ? 0 : 190); return () => clearTimeout(t); }, [shown]);

  const step = steps.at(-1), asks = using && step?.state === "asking";
  const bad = !!state?.startsWith("!"), failed = state === "done" && step?.state === "failed";
  const answer = (a: "once" | "chat" | "no") => { setBusy(true); void api.answerTool(step!.id, a).catch(() => setBusy(false)); };
  const open = <Round label="Open Fluffin" onClick={() => void api.showMain().catch(() => {})}><PanelsTopLeft size={17} /></Round>;
  const move = still() ? { duration: 0 } : MOVE;
  const view = bad ? "bad" : call ? "call" : asks ? "asks" : state;
  return (
    <div className="ear fixed inset-0 overflow-hidden" onPointerMove={() => setOver(true)} onPointerLeave={() => setOver(false)}>
      <AnimatePresence>
        {shown && (
          <motion.div key="bar" role="status" className="absolute left-1/2" style={{ bottom: FLOOR, x: "-50%" }} initial={{ y: 130, scale: 0.7, opacity: 0 }} animate={{ y: 0, scale: 1, opacity: 1 }} exit={{ y: 130, scale: 0.75, opacity: 0, transition: { duration: still() ? 0 : 0.28, ease: [0.5, 0, 0.8, 0.4] } }} transition={move}>
            <motion.div className="bar-body relative overflow-hidden bg-panel" initial={{ width: 104, height: 62 }} animate={rolled ? { width: size.w, height: size.h } : { width: 104, height: 62 }} transition={move}>
              <div ref={inner} className="absolute bottom-0 left-0 w-max">
                <motion.div key={view} initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: still() ? 0 : 0.2, delay: still() ? 0 : 0.05 }} className="min-h-[62px] py-2.5 pr-3 pl-[116px]">
                  <div className="flex min-h-[42px] items-center gap-4">
                    {state === "listening" && <><Wave /><Lines title="Listening" hint="Let go and it is typed" /></>}
                    {state === "writing" && <Lines title="Writing it down" hint="Turning your words into text" />}
                    {bad && <Lines title="That did not work" hint={state!.slice(1)} />}
                    {call && <><Wave /><Lines title={CALL[call] ?? "On a call"} hint={call === "asking" ? "Or press a button in Fluffin" : "On a call with Pombo"} /><span className="flex">{open}<Round label="Hang up" tone="end" onClick={() => void api.hangUp().catch(() => {})}><PhoneOff size={16} /></Round></span></>}
                    {using && <><Lines wide={asks} title={asks ? step.title : step?.state === "running" ? step.title : "Thinking about the next step"} hint={asks ? "May he do this?" : "Esc or your mouse stops him"} steps={asks ? 0 : steps.length} /><Round label="Stop" tone="stop" onClick={() => void api.stopPc().catch(() => {})}><Square size={13} fill="currentColor" /></Round></>}
                    {ended && <>
                      {state === "done" && !failed && <span className="done-ring flex size-7 shrink-0 items-center justify-center rounded-full bg-great/15 text-great"><Check size={16} strokeWidth={2.6} /></span>}
                      <Lines title={state === "stopped" ? "Stopped" : failed ? "That did not work" : "Done"} hint={state === "stopped" ? "Pombo does nothing more on your PC" : reply && reply !== "Done." ? reply : step?.title} />
                      <span className="flex">{open}<Round label="Close" onClick={leave}><X size={17} /></Round></span>
                    </>}
                    {(state === "writing" || bad) && <span className="w-2" />}
                  </div>
                  {asks && (
                    <div role="group" aria-label="May Pombo do this?" className="mt-2.5 mb-1 flex gap-2">
                      <Button variant="primary" disabled={busy} onClick={() => answer("chat")}>Yes, go on</Button>
                      <Button disabled={busy} onClick={() => answer("once")}>Just this step</Button>
                      <Button variant="ghost" disabled={busy} onClick={() => answer("no")}>No</Button>
                    </div>
                  )}
                </motion.div>
              </div>
              {((using && !asks) || state === "writing" || call === "working") && <span aria-hidden className="bar-run" />}
            </motion.div>
            <Companion size={POMBO} live={(using && !asks) || call === "thinking" || call === "working"} typing={asks || state === "listening" || call === "hearing" || call === "asking"} trouble={bad || failed || state === "stopped"} reply={state === "done" ? "Great, all done!" : undefined} className="absolute bottom-[-3px] left-0" />
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
