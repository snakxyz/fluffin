// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { fit, loop, still } from "../src/lib/paint";
import { Pinned } from "./scrub";
import { Title } from "./scenes";

function Picture({ on }: { on: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current!, small = document.createElement("canvas"), s = small.getContext("2d")!, art = document.createElement("canvas"), a = art.getContext("2d")!;
    [art.width, art.height] = [480, 300];
    a.fillStyle = "#24455c"; a.fillRect(0, 0, 480, 300);
    a.fillStyle = "#f3e3b8"; a.beginPath(); a.arc(338, 92, 42, 0, 7); a.fill();
    const hill = (colour: string, y: number, size: number, off: number) => { a.fillStyle = colour; a.beginPath(); a.moveTo(0, 300); for (let x = 0; x <= 480; x += 4) a.lineTo(x, y + Math.sin(x / 74 + off) * size + Math.sin(x / 31 + off * 2) * size * 0.3); a.lineTo(480, 300); a.fill(); };
    hill("#3b6a74", 176, 30, 0.6); hill("#2c5450", 214, 22, 2.4); hill("#173632", 252, 13, 4.4);
    a.fillStyle = "#0e2422";
    for (const [x, y, k] of [[74, 250, 1.2], [106, 257, 0.8], [402, 254, 1], [428, 250, 1.4]] as const) for (let j = 0; j < 3; j++) { a.beginPath(); a.moveTo(x, y - (66 - j * 15) * k); a.lineTo(x - (9 + j * 5) * k, y - (32 - j * 16) * k); a.lineTo(x + (9 + j * 5) * k, y - (32 - j * 16) * k); a.fill(); }
    let t = 0;
    const l = loop((dt) => {
      const f = fit(c);
      if (!f) return false;
      const { g, w, h } = f;
      t = still() ? 1 : Math.min(1, t + dt / 2600);
      const wide = Math.max(4, Math.round(6 * 80 ** (t ** 1.25)));
      [small.width, small.height] = [wide, Math.round(wide * 0.625)];
      s.drawImage(art, 0, 0, small.width, small.height);
      const noise = (1 - t) ** 2 * 0.75;
      if (noise > 0.01 && wide < 260) for (let y = 0; y < small.height; y++) for (let x = 0; x < wide; x++) { s.fillStyle = Math.random() > 0.5 ? `rgb(245 244 240 / ${noise * Math.random()})` : `rgb(20 24 28 / ${noise * Math.random()})`; s.fillRect(x, y, 1, 1); }
      g.imageSmoothingEnabled = t === 1;
      g.drawImage(t === 1 ? art : small, 0, 0, w, h);
      return t < 1;
    });
    if (on) l.wake();
    else { const f = fit(c); if (f) { f.g.fillStyle = "#24455c"; f.g.fillRect(0, 0, f.w, f.h); } }
    return () => l.stop();
  }, [on]);
  return <canvas ref={ref} className="art" />;
}

const PLACES: { name: string; words: string; feel: string; scene: (on: boolean) => ReactNode }[] = [
  { name: "Reads your files", words: "Drop in a PDF or a Word file and ask. He tells you which page it was on.", feel: "curious", scene: () => (
    <div className="page"><b>Rental agreement</b>{[96, 88, 93, 70, 0, 91, 84, 95, 62].map((w, i) => <i key={i} style={{ width: `${w}%` }} data-mark={i === 6} />)}<p>Two months' notice. Page 4.</p></div>
  ) },
  { name: "Draws pictures", words: "Describe it and wait a moment. Short videos too, if your graphics card can take it.", feel: "happy", scene: (on) => <div className="frame"><Picture on={on} /><p>Quiet hills, big moon</p></div> },
  { name: "Reminds you", words: "Say “remind me at six” in your own words. It works in several languages.", feel: "excited", scene: () => (
    <svg viewBox="-110 -110 220 220" className="clock"><circle r="100" />{Array.from({ length: 12 }, (_, i) => <line key={i} y1="-88" y2={i % 3 ? "-80" : "-72"} transform={`rotate(${i * 30})`} />)}<path d="M0 10V-52" className="hour" /><path d="M0 14V-78" className="minute" /><circle r="6" className="hub" /></svg>
  ) },
  { name: "Types what you say", words: "Hold a key and speak. The words land in whatever program you have open.", feel: "happy", scene: () => (
    <div className="speech"><div>{Array.from({ length: 30 }, (_, i) => <i key={i} style={{ "--i": i, "--h": (0.25 + 0.75 * Math.abs(Math.sin(i * 1.7) * Math.cos(i * 0.6))).toFixed(2) } as CSSProperties} />)}</div><p>{"Running late, start without me.".split(" ").map((w, i) => <span key={i} style={{ "--i": i } as CSSProperties}>{w} </span>)}</p></div>
  ) },
  { name: "Fixes the email", words: "Mark a text in any program. He makes it kinder, shorter or just correct.", feel: "worried", scene: () => <div className="email"><p className="was">I already said no. Stop asking.</p><p className="is">Thanks for thinking of me, but I'll pass this time.</p></div> },
  { name: "Learns new tricks", words: "Add extensions and skills when you need them. Nothing is installed before you say so.", feel: "proud", scene: () => <ul className="slots">{["Figma", "Caveman", "Token Saver", "Your own"].map((n, i) => <li key={n} style={{ "--i": i } as CSSProperties}><i /><span>{n}</span></li>)}</ul> },
];

export function Tour() {
  const [at, setAt] = useState(0);
  const track = useRef<HTMLDivElement>(null);
  return (
    <Pinned id="more" length={5.2} feel={PLACES[at]!.feel} className="tour" light tell={(q) => {
      const p = Math.min(1, Math.max(0, (q - 0.05) / 0.88));
      const t = track.current!;
      t.style.setProperty("--go", `${-p * (t.scrollWidth - t.parentElement!.clientWidth)}px`);
      setAt(Math.min(PLACES.length - 1, Math.floor(p * PLACES.length * 0.9999)));
    }}>
      <div className="tour-head"><Title>And the rest of his day</Title></div>
      <div className="track-window">
        <div ref={track} className="track">
          {PLACES.map((x, i) => (
            <article key={x.name} data-on={i <= at} data-now={i === at}>
              <div className="scene" aria-hidden>{x.scene(i <= at)}</div>
              <h3>{x.name}</h3>
              <p>{x.words}</p>
            </article>
          ))}
        </div>
      </div>
      <div className="walk"><div data-perch data-hop className="perch" /></div>
    </Pinned>
  );
}
