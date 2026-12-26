// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { Check, MousePointer2, RotateCcw, Square, Trash2 } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { MemoryField, type Region } from "../src/components/MemoryField";
import { measure } from "../src/components/Snack";
import { fit, loop, still } from "../src/lib/paint";
import { useScrub } from "./scrub";
import { feel, useStore } from "./store";

const GB = 1024 ** 3;

export function useSeen<T extends HTMLElement>(part = 0.45): [RefObject<T | null>, boolean] {
  const ref = useRef<T>(null);
  const [seen, setSeen] = useState(false);
  useEffect(() => {
    const io = new IntersectionObserver(([e]) => e?.isIntersecting && (setSeen(true), io.disconnect()), { threshold: part });
    io.observe(ref.current!);
    return () => io.disconnect();
  }, []);
  return [ref, seen];
}
function useStep(on: boolean, waits: (number | null)[]): [number, (n: number) => void] {
  const [n, setN] = useState(0);
  useEffect(() => {
    const wait = waits[n];
    if (!on || wait == null) return;
    const id = setTimeout(() => setN(n + 1), still() ? Math.min(wait, 500) : wait);
    return () => clearTimeout(id);
  }, [on, n]);
  return [n, setN];
}
function useTyped(text: string, on: boolean, every = 42) {
  const [n, setN] = useState(0);
  useEffect(() => { if (!on) setN(0); }, [on]);
  useEffect(() => {
    if (!on || n >= text.length) return;
    const id = setTimeout(() => setN(still() ? text.length : n + 1), every);
    return () => clearTimeout(id);
  }, [on, n, text]);
  return on ? text.slice(0, n) : "";
}

export function Title({ children }: { children: string }) {
  const [ref, seen] = useSeen<HTMLHeadingElement>(0.3);
  return (
    <h2 ref={ref} className="title" data-seen={seen}>
      {children.split(" ").map((w, i) => <span key={i} className="clip"><span style={{ transitionDelay: `${i * 55}ms` }}>{w}</span>{" "}</span>)}
    </h2>
  );
}

const MODELS = [
  { name: "Qwen3 0.6B", size: 639446688 },
  { name: "Qwen3 4B", size: 2497280256 },
  { name: "Qwen3 8B", size: 5027783488 },
  { name: "Qwen3 14B", size: 9001752960 },
  { name: "Qwen3 32B", size: 19762149024 },
];
const CARDS = [4, 6, 8, 12, 16, 24];
export function Fits() {
  const [card, setCard] = useState(2), [pick, setPick] = useState(2);
  const gb = CARDS[card]!, m = MODELS[pick]!;
  const regions: Region[] = useMemo(() => [{ id: "gpu", name: "Graphics memory", total: gb * GB, used: 0.8 * GB }, { id: "ram", name: "System memory", total: 16 * GB, used: 6 * GB }], [gb]);
  const plan = useMemo(() => {
    const kvCache = 0.9 * GB, overhead = 0.6 * GB, total = m.size + kvCache + overhead;
    const onGpu = Math.min(total, (gb - 0.8) * GB), onRam = total - onGpu;
    return { weights: m.size, kvCache, overhead, total, onGpu, onRam, level: "good" as const, headline: "", reasons: [], mode: "gpu" as const, vramUsable: 0, ramUsable: 0, ramAvailableNow: 0, diskNeeded: 0, diskFree: null, diskOk: true };
  }, [gb, m]);
  const says = plan.onRam < GB * 0.1 ? "fits" : plan.onRam > 10 * GB ? "no" : "slow";
  const [ref, seen] = useSeen<HTMLDivElement>(0.3);
  const touched = useRef(false);
  useEffect(() => { if (touched.current) feel(says === "fits" ? "excited" : says === "slow" ? "worried" : "sad"); }, [says, pick, card]);
  const try_ = (f: () => void) => { touched.current = true; f(); };
  return (
    <div ref={ref}>
      <div className="picks" role="group" aria-label="Model">
        {MODELS.map((x, i) => <button key={x.name} type="button" aria-pressed={i === pick} onClick={() => try_(() => setPick(i))}>{x.name}</button>)}
      </div>
      <div className="bars mt-10 min-h-[190px]">{seen && <MemoryField regions={regions} model={plan as never} />}</div>
      <div className="mt-8 grid gap-6 md:grid-cols-2 md:items-end">
        <label className="block">
          <span className="flex justify-between"><span className="text-muted">Your graphics card</span><b className="tnum font-semibold">{gb} GB</b></span>
          <input type="range" min={0} max={CARDS.length - 1} value={card} aria-valuetext={`${gb} GB`} onChange={(e) => try_(() => setCard(+e.target.value))} style={{ "--at": `${(card / (CARDS.length - 1)) * 100}%` } as never} />
        </label>
        <p key={says} className="verdict" data-says={says} aria-live="polite">
          {says === "fits" ? "Fits. Answers come fast." : says === "slow" ? `Runs, but slower. ${(plan.onRam / GB).toFixed(1)} GB goes to normal memory.` : "Too big for this PC."}
        </p>
      </div>
      <p className="small mt-6">A rough version: the real file size, plus 1.5 GB to work in. The app measures your PC and does it properly.</p>
    </div>
  );
}

const TALK = [
  { who: "you", state: "Listening", text: "What can I make with eggs and old bread?", wait: 3000 },
  { who: "", state: "Thinking", text: "", wait: 1300 },
  { who: "pombo", state: "Talking", text: "French toast! Got milk?", wait: 2700 },
  { who: "you", state: "Listening", text: "I do. How much?", wait: 2200 },
  { who: "", state: "Thinking", text: "", wait: 1000 },
  { who: "pombo", state: "Talking", text: "Half a cup for two eggs. Soak it, then fry it.", wait: 3600 },
];
export function CallScene({ here }: { here: boolean }) {
  const [n, setN] = useState(0);
  const now = TALK[n % TALK.length]!;
  useEffect(() => {
    if (!here) return;
    const id = setTimeout(() => setN(n + 1), now.wait);
    return () => clearTimeout(id);
  }, [here, n]);
  useEffect(() => {
    if (!here) return;
    useStore.setState({ speaking: now.who === "pombo", feeling: now.who === "pombo" ? "happy" : now.who === "you" ? "curious" : "thinking" });
    return () => useStore.setState({ speaking: false, feeling: null });
  }, [here, n]);
  return (
    <div className="call-scene">
      <Wave mode={!here ? "" : now.who} />
      <div data-perch className="perch w-[min(74vw,400px)]" />
      <p className="state">{now.state}</p>
      <p key={n} className="line" data-who={now.who}>{now.text || " "}</p>
    </div>
  );
}
function Wave({ mode }: { mode: string }) {
  const ref = useRef<HTMLCanvasElement>(null), what = useRef(mode), wake = useRef(() => {});
  what.current = mode;
  useEffect(() => wake.current(), [mode]);
  useEffect(() => {
    const c = ref.current!;
    let power = 0;
    const l = loop((dt, t) => {
      const f = fit(c);
      if (!f) return false;
      const { g, w, h } = f, m = what.current, count = Math.floor(w / 11);
      power += ((m === "you" ? 0.5 : m === "pombo" ? 1 : 0.06) - power) * (1 - Math.exp(-dt / 160));
      g.clearRect(0, 0, w, h);
      g.fillStyle = getComputedStyle(c).color;
      for (let i = 0; i < count; i++) {
        const u = Math.abs(i / (count - 1) - 0.5) * 2, edge = 1 - u ** 3;
        const v = 0.5 + 0.5 * Math.sin(t / 130 - u * 9) * Math.sin(t / 310 + i * 0.9);
        const tall = 5 + v * edge * power * (h - 5);
        g.globalAlpha = 0.16 + 0.5 * edge * Math.min(1, power + 0.2);
        g.beginPath(); g.roundRect(i * 11, (h - tall) / 2, 4, tall, 2); g.fill();
      }
      return !still() && (!!m || power > 0.07);
    });
    wake.current = l.wake;
    l.wake();
    const ro = new ResizeObserver(l.wake);
    ro.observe(c);
    return () => { l.stop(); ro.disconnect(); };
  }, []);
  return <canvas ref={ref} aria-hidden className="wave" />;
}

const LIST = "lemons\nbread\nmilk";
export function Desk({ here }: { here: boolean }) {
  const [ref, seen] = useSeen<HTMLDivElement>(0.6);
  const grow = useScrub<HTMLDivElement>("pass", (p) => grow.current!.style.setProperty("--open", String(Math.min(1, Math.max(0, p * 2.9 - 0.1)))));
  const [n, go] = useStep(here && seen, [900, 1500, 1500, null, null, null]);
  const [no, setNo] = useState(false);
  const typed = useTyped(LIST, n >= 4, 75);
  useEffect(() => {
    if (!here) return;
    feel(no ? "calm" : n === 3 ? "curious" : n >= 5 ? "proud" : n ? "thinking" : "happy");
    return () => feel(null);
  }, [n, no, here]);
  useEffect(() => {
    if (n !== 4 || no || typed !== LIST) return;
    const id = setTimeout(() => go(5), 450);
    return () => clearTimeout(id);
  }, [n, no, typed]);
  const again = () => { setNo(false); go(0); };
  const lines: [string, string] = no ? ["Okay, I won't", "Nothing was changed"] : ([["Open Notepad", "Esc or your mouse stops him"], ["Open Notepad", "Esc or your mouse stops him"], ["Click the text", "Esc or your mouse stops him"], ["Write “lemons, bread, milk” in Notepad", "May he do this?"], ["Writing", "Esc or your mouse stops him"], ["Done", "Your shopping list is in Notepad"]] as [string, string][])[Math.min(n, 5)]!;
  return (
    <div ref={grow}><div ref={ref} className="desk">
      <p className="ask">Open Notepad and write my shopping list: lemons, bread, milk</p>
      <div className="note" data-open={n >= 1}>
        <div className="note-top"><span>Untitled</span><i /><i /><i /></div>
        <pre>{typed}<b className="caret" data-on={n >= 2 && n < 5} /></pre>
      </div>
      <MousePointer2 aria-hidden className="hand" data-at={no || n >= 5 ? "rest" : n >= 2 ? "text" : n >= 1 ? "note" : "rest"} />
      <div className="dock">
        <div data-perch className="perch w-[112px] shrink-0" />
        <div key={lines[0]} className="dock-words"><p>{lines[0]}</p><span>{lines[1]}</span></div>
        {n === 3 && !no && <div className="dock-ask"><button type="button" className="yes" onClick={() => go(4)}>Yes, go on</button><button type="button" onClick={() => setNo(true)}>No</button></div>}
        {(no || n >= 5) && <button type="button" className="dock-round" aria-label="Play it again" onClick={again}><RotateCcw size={16} /></button>}
        {!no && n !== 3 && n < 5 && <button type="button" className="dock-round" aria-label="Stop" onClick={() => setNo(true)}><Square size={13} fill="currentColor" /></button>}
      </div>
    </div></div>
  );
}

function Game() {
  const [secret, setSecret] = useState(() => 1 + Math.floor(Math.random() * 20));
  const [said, setSaid] = useState<[number, string][]>([]), [text, setText] = useState("");
  const won = said.at(-1)?.[0] === secret;
  const guess = () => {
    const n = parseInt(text, 10);
    setText("");
    if (!(n >= 1 && n <= 20)) return setSaid([[NaN, "A number from 1 to 20"]]);
    setSaid((s) => [...s, [n, n === secret ? "That's it!" : n < secret ? "Too low" : "Too high"] as [number, string]].slice(-3));
    feel(n === secret ? "love" : "excited");
  };
  return (
    <form className="game" onSubmit={(e) => { e.preventDefault(); guess(); }}>
      <div aria-live="polite">{said.map(([n, s], i) => <p key={`${i}${n}${s}`} data-won={n === secret}>{n === n && <span>Your guess: {n}</span>}{n === secret && <Check size={16} />}{s}</p>)}</div>
      {won ? <button type="button" className="again" onClick={() => { setSaid([]); setSecret(1 + Math.floor(Math.random() * 20)); }}>Play again</button>
        : <label>Your guess: <input inputMode="numeric" maxLength={2} value={text} placeholder="1 to 20" onChange={(e) => setText(e.target.value.replace(/\D/g, ""))} /><button type="submit">Guess</button></label>}
    </form>
  );
}

export function Code({ here }: { here: boolean }) {
  const [ref, seen] = useSeen<HTMLDivElement>(0.35);
  const [n, go] = useStep(seen, [350, 260, 260, 260, 260, 1000, 1900, 1300, 1000, null]);
  useEffect(() => {
    if (!here) return;
    feel(n < 5 ? "thinking" : n < 7 ? "worried" : n < 9 ? "curious" : "proud");
    return () => feel(null);
  }, [n, here]);
  const fixed = n >= 7;
  const rows: ReactNode[] = [
    <><i>import</i> random</>,
    <>secret = random.randint(<u>1</u>, <u>20</u>)</>,
    <span key={fixed ? "new" : "old"} className={fixed ? "mended" : ""}>guess = {fixed && <b>int(</b>}input(<em>"Your guess: "</em>){fixed && <b>)</b>}</span>,
    <><i>if</i> guess &lt; secret:</>,
    <>    print(<em>"Too low"</em>)</>,
    <><i>elif</i> guess &gt; secret:</>,
    <>    print(<em>"Too high"</em>)</>,
  ];
  return (
    <div ref={ref} className="code">
      <div className="code-top"><span>guess.py</span>{n >= 9 && <button type="button" onClick={() => go(0)}><RotateCcw size={14} /> Again</button>}</div>
      <ol>{rows.map((r, i) => <li key={i} data-on={n > Math.min(i, 4)} style={{ transitionDelay: i > 4 ? `${(i - 4) * 130}ms` : undefined }} data-bad={n >= 6 && n < 7 && i === 3} data-good={fixed && i === 2}>{r}</li>)}</ol>
      <div className="run" data-on={n >= 6}>
        {n >= 9 ? <Game /> : n < 7 ? <p className="bad">TypeError: '&lt;' not supported between instances of 'str' and 'int'</p> : <p>Fixed line 3. Running it again.</p>}
      </div>
    </div>
  );
}

const CHATS = [{ id: "a", title: "Birthday text for Nina" }, { id: "b", title: "Why is my code crying" }, { id: "c", title: "Things I will not cook again" }, { id: "d", title: "Name for a goldfish" }];
export function Chats() {
  const [gone, setGone] = useState<string[]>([]);
  const busy = useStore((s) => !!s.snack);
  const eat = (c: (typeof CHATS)[number]) => {
    if (busy) return;
    const bite = measure(c.id);
    setGone((g) => [...g, c.id]);
    if (bite) useStore.setState({ snack: { ...bite, title: c.title } });
  };
  const left = CHATS.filter((c) => !gone.includes(c.id));
  return (
    <div className="chats">
      {CHATS.map((c) => (
        <div key={c.id} className="chat-fold" data-open={!gone.includes(c.id)} inert={gone.includes(c.id)}>
          <div><div className="chat" data-chat={c.id}><span>{c.title}</span><button type="button" disabled={busy} aria-label={`Delete ${c.title}`} onClick={() => eat(c)}><Trash2 size={18} /></button></div></div>
        </div>
      ))}
      <p className="small mt-5 min-h-10">{left.length ? "Press a bin." : busy ? " " : <>All gone. <button type="button" className="link" onClick={() => setGone([])}>Bake new ones</button></>}</p>
    </div>
  );
}

const HOSTS = [
  ["Hugging Face, Ollama", "Model lists and downloads"],
  ["GitHub", "The engine, skills, updates"],
  ["DuckDuckGo, Wikipedia", "Only if you turn on web search"],
  ["npm, Node.js", "Only when you add an extension"],
  ["Microsoft", "Only if a Windows part is missing"],
];
export function Plug() {
  const [cut, setCut] = useState(false);
  const [ref, seen] = useSeen<HTMLDivElement>(0.35);
  const svg = useRef<SVGSVGElement>(null);
  const [wide, setWide] = useState(300);
  useEffect(() => {
    const ro = new ResizeObserver(([e]) => e && setWide(Math.max(1, e.contentRect.width)));
    ro.observe(svg.current!);
    return () => ro.disconnect();
  }, []);
  const flip = () => { setCut(!cut); feel(cut ? null : "proud"); };
  return (
    <div ref={ref} className="plug" data-cut={cut} data-seen={seen}>
      <div className="plug-pc">
        <p>Your PC</p>
        <span>Chats, files, voice and memory stay in here</span>
        <button type="button" role="switch" aria-checked={cut} onClick={flip}><i />Local-only mode</button>
      </div>
      <svg ref={svg} aria-hidden>
        {HOSTS.map((_, i) => { const y = 40 + i * 80, d = `M0 200 C${wide * 0.55} 200 ${wide * 0.4} ${y} ${wide} ${y}`; return <g key={i} style={{ "--i": i } as never}><path d={d} pathLength={1} className="wire" /><path d={d} pathLength={1} className="spark" /></g>; })}
      </svg>
      <ul>{HOSTS.map(([name, why], i) => <li key={name} style={{ "--i": i } as never}><p>{name}</p><span>{cut ? "Blocked" : why}</span></li>)}</ul>
    </div>
  );
}
