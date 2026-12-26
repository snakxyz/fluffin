// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import { still } from "../lib/paint";
import { attempt, toast, useStore } from "../lib/store";
import { Fluff } from "./Fluff";
import { Confirm, cx } from "./ui";

interface Sheet { title: string; from: { x: number; y: number } | null }
export interface Sweep { sheets: Sheet[]; total: number }

const MOST = 8, SIZE = 220, WIDE = 224, HIGH = 36, GAP = 11, WALK = 262, FLOOR = 0.93;
const chats = (n: number) => `${n.toLocaleString("en")} ${n === 1 ? "chat" : "chats"}`;

async function gather(): Promise<Sweep> {
  const all = await api.conversations("").catch(() => []);
  const rows = new Map([...document.querySelectorAll<HTMLElement>("[data-chat]")].map((e) => [e.dataset.chat!, e.getBoundingClientRect()]));
  const seen = all.filter((c) => { const r = rows.get(c.id); return r && r.bottom > 0 && r.top < innerHeight; });
  const some = [...seen, ...all.filter((c) => !seen.includes(c))].slice(0, all.length > MOST ? MOST - 1 : MOST);
  const sheets: Sheet[] = some.map((c) => { const r = rows.get(c.id); return { title: c.title, from: r && seen.includes(c) ? { x: r.left, y: r.top } : null }; });
  if (all.length > MOST) sheets.push({ title: `and ${(all.length - sheets.length).toLocaleString("en")} more`, from: null });
  return { sheets, total: all.length };
}

export function ClearChats({ open, onClose, onDone }: { open: boolean; onClose: () => void; onDone?: () => void }) {
  const [busy, setBusy] = useState(false);
  const wipe = async () => {
    setBusy(true);
    const sweep = await gather();
    const n = await attempt(api.deleteAllConversations());
    setBusy(false);
    onClose();
    if (n == null) return;
    const show = n > 0 && sweep.sheets.length > 0 && !still() && useStore.getState().settings?.companion;
    useStore.setState({ conversationId: null, lastReply: null, sweep: show ? { ...sweep, total: n } : null });
    onDone?.();
    if (!show) toast(`Deleted ${chats(n)}`, "good");
  };
  return <Confirm open={open} title="Delete all chats?" action="Delete all chats" danger busy={busy} onClose={onClose} onConfirm={() => void wipe()}>Every chat is deleted from this computer, also those in workspaces. This cannot be undone. Export them under Settings, Privacy first if you may need them.</Confirm>;
}

export function Cleanup() {
  const sweep = useStore((s) => s.sweep);
  return sweep ? <Scene key={sweep.sheets.map((s) => s.title).join()} sweep={sweep} /> : null;
}

type Phase = "grab" | "walk" | "throw" | "end" | "out";
function Scene({ sweep: { sheets, total } }: { sweep: Sweep }) {
  const fur = useStore((s) => s.settings?.fur), hat = useStore((s) => s.settings?.hat);
  const [phase, setPhase] = useState<Phase>("grab");
  const ride = useRef<HTMLDivElement>(null), bin = useRef<HTMLDivElement>(null), mouth = useRef<HTMLSpanElement>(null);
  const cards = useRef<(HTMLDivElement | null)[]>([]);
  const n = sheets.length;

  useEffect(() => {
    const timers: number[] = [];
    const at = (ms: number, run: () => void) => timers.push(window.setTimeout(run, ms));
    const running: Animation[] = [];
    const play = (el: Element, frames: Keyframe[], o: KeyframeAnimationOptions) => { const a = el.animate(frames, { fill: "both", ...o }); running.push(a); return a; };
    cards.current.slice(0, n).forEach((el, i) => {
      if (!el) return;
      const to = el.getBoundingClientRect(), from = sheets[i]!.from ?? { x: -WIDE - 40, y: innerHeight * 0.45 + i * 14 };
      const dx = from.x - to.left, dy = from.y - to.top, turn = i % 2 ? 7 : -7;
      play(el, [{ transform: `translateX(${dx}px)` }, { transform: "none" }], { duration: 560, delay: 90 + i * 62, easing: "cubic-bezier(.45,.05,.35,1)" });
      play(el.firstElementChild!, [
        { transform: `translateY(${dy}px) rotate(0deg)`, easing: "cubic-bezier(.2,.7,.4,1)" },
        { transform: `translateY(${Math.min(dy, 0) - 90}px) rotate(${turn}deg)`, offset: 0.52, easing: "cubic-bezier(.6,0,.8,.5)" },
        { transform: `translateY(4px) rotate(${turn / 4}deg)`, offset: 0.92 },
        { transform: `translateY(0px) rotate(${(i % 3) - 1}deg)` },
      ], { duration: 560, delay: 90 + i * 62 });
    });
    const caught = 90 + (n - 1) * 62 + 620, there = caught + 980;
    at(caught, () => setPhase("walk"));
    at(there, () => {
      setPhase("throw");
      const goal = mouth.current!.getBoundingClientRect();
      [...cards.current.slice(0, n)].reverse().forEach((el, i) => {
        if (!el) return;
        const r = el.getBoundingClientRect(), dx = goal.left - r.left - r.width / 2, dy = goal.top - r.top - r.height / 2, delay = 70 + i * 68;
        play(el, [{ transform: "none" }, { transform: `translateX(${dx}px)` }], { duration: 520, delay, easing: "cubic-bezier(.3,.3,.6,1)" });
        play(el.firstElementChild!, [
          { transform: "translateY(0px) rotate(0deg) scale(1)", easing: "cubic-bezier(.15,.6,.45,1)" },
          { transform: `translateY(${Math.min(0, dy) - 120}px) rotate(${i % 2 ? 40 : 65}deg) scale(.72)`, offset: 0.48, easing: "cubic-bezier(.55,0,.9,.55)" },
          { transform: `translateY(${dy}px) rotate(${i % 2 ? 84 : 96}deg) scale(.36)`, offset: 0.9, opacity: 1 },
          { transform: `translateY(${dy + 46}px) rotate(90deg) scale(.34)`, opacity: 0 },
        ], { duration: 520, delay });
        at(delay + 460, () => bin.current?.animate([{ transform: "none" }, { transform: "scale(1.05,.95)" }, { transform: "none" }], { duration: 130, easing: "ease-out" }));
      });
    });
    const full = there + 70 + (n - 1) * 68 + 560;
    at(full, () => {
      setPhase("end");
      at(170, () => bin.current?.animate([0, -4, 4, -2.5, 1.5, 0].map((d) => ({ transform: `rotate(${d}deg)` })), { duration: 420, easing: "ease-out" }));
    });
    at(full + 1700, () => setPhase("out"));
    const skip = (e: Event) => { if (e instanceof KeyboardEvent && ["Shift", "Control", "Alt", "Meta"].includes(e.key)) return; setPhase("out"); };
    addEventListener("keydown", skip);
    return () => { timers.forEach(clearTimeout); running.forEach((a) => a.cancel()); removeEventListener("keydown", skip); };
  }, []);
  useEffect(() => {
    if (phase !== "out") return;
    const t = setTimeout(() => useStore.setState({ sweep: null }), 240);
    return () => clearTimeout(t);
  }, [phase]);

  const open = phase === "walk" || phase === "throw", ended = phase === "end" || phase === "out";
  const top = SIZE * FLOOR - SIZE * 0.27 * 2.42 - (hat && hat !== "none" ? 40 : 0);
  return (
    <div className={cx("sweep fixed inset-0 z-50 grid place-items-center overflow-hidden", phase === "out" && "sweep-out")} onPointerDown={() => setPhase("out")}>
      <div className="relative" style={{ width: SIZE + WALK + 120, height: SIZE + 70 }}>
        <Bin part="back" open={open} className="absolute" />
        <div className="absolute top-0 left-0"><Fluff size={SIZE} fur={fur} hat={hat} to={phase === "grab" ? 0 : WALK - 112} carry={phase === "grab" || phase === "walk"} ride={ride} playful={false} feeling={ended ? "proud" : phase === "throw" ? "excited" : phase === "walk" ? "happy" : "surprised"} /></div>
        <div ref={ride} className="absolute" style={{ left: (SIZE - WIDE) / 2, top: top - HIGH, width: WIDE, height: HIGH }}>
          {sheets.map((s, i) => (
            <div key={i} ref={(e) => { cards.current[i] = e; }} aria-hidden className="absolute inset-x-0 will-change-transform" style={{ top: -i * GAP, zIndex: n - i }}>
              <div className="sheet flex items-center truncate rounded-lg px-3 text-sm will-change-transform" style={{ height: HIGH }}><span className="truncate">{s.title}</span></div>
            </div>
          ))}
        </div>
        <div ref={bin} className="absolute right-0 origin-bottom" style={{ top: SIZE * FLOOR - 128, width: 112, height: 132 }}>
          <span ref={mouth} className="absolute top-2 left-1/2" />
          <Bin part="front" open={open} />
        </div>
        <p role="status" className={cx("display absolute inset-x-0 bottom-0 text-center text-2xl", ended ? "rise" : "opacity-0")}>{ended ? `${chats(total)} deleted` : ""}</p>
      </div>
    </div>
  );
}

function Bin({ part, open, className }: { part: "back" | "front"; open: boolean; className?: string }) {
  if (part === "back")
    return <svg aria-hidden viewBox="0 0 112 132" className={cx("right-0", className)} style={{ top: SIZE * FLOOR - 128, width: 112, height: 132 }}><ellipse cx="56" cy="128" rx="46" ry="5" fill="rgb(0 0 0 / .3)" /><ellipse cx="56" cy="22" rx="43" ry="9" fill="#1b1d20" /></svg>;
  return (
    <svg aria-hidden viewBox="0 0 112 132" width="112" height="132" className="overflow-visible">
      <path d="M13 22c0 5 19 9 43 9s43-4 43-9l-7 97c-.5 5-16 9-36 9s-35.500-4-36-9z" fill="#8b929b" />
      <path d="M13 22c0 5 19 9 43 9V128c-20 0-35.500-4-36-9z" fill="#a2a9b1" />
      <path d="M32 42l4 74M56 44v75M80 42l-4 74" stroke="#5f666f" strokeWidth="4" strokeLinecap="round" fill="none" />
      <path d="M13 22c0 5 19 9 43 9s43-4 43-9" stroke="#c6ccd2" strokeWidth="4" strokeLinecap="round" fill="none" />
      <g className="bin-lid" data-open={open}>
        <path d="M46 7c0-9 20-9 20 0" stroke="#8b929b" strokeWidth="5" strokeLinecap="round" fill="none" />
        <path d="M9 21c2-9 22-14 47-14s45 5 47 14c0 4-21 8-47 8S9 25 9 21z" fill="#b4bac1" />
        <path d="M9 21c0 4 21 8 47 8s47-4 47-8" stroke="#737a83" strokeWidth="2.500" fill="none" />
      </g>
    </svg>
  );
}
