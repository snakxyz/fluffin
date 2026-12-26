// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useState } from "react";
import { createRoot } from "react-dom/client";
import { Volume2 } from "lucide-react";
import { Mark } from "../src/components/brand";
import { Snack } from "../src/components/Snack";
import { css, FURS } from "../src/lib/fur";
import { HATS } from "../src/lib/hats";
import { sayHello, Traveller } from "./pombo";
import { CallScene, Chats, Code, Desk, Fits, Lit, Plug, Title } from "./scenes";
import { dress, useStore } from "./store";
import "./site.css";

const HOME = import.meta.env.VITE_OWNER || (location.hostname.endsWith(".github.io") ? location.hostname.split(".")[0] : "");
const REPO = `https://github.com/${HOME ? `${HOME}/fluffin` : "search?q=fluffin"}`;
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const pace = () => { document.documentElement.dataset.animation = calm.matches ? "off" : "full"; };
pace();
calm.addEventListener("change", pace);

function Wardrobe() {
  const { fur, hat } = useStore((s) => s.settings);
  return (
    <div className="grid gap-9">
      <div className="furs" role="group" aria-label="Colour">
        {Object.entries(FURS).map(([id, f]) => <button key={id} type="button" aria-label={f.name} title={f.name} aria-pressed={fur === id} style={{ background: css(f.colour.tip), "--deep": css(f.colour.inner) } as never} onClick={() => dress({ fur: id })} />)}
      </div>
      <div className="picks" role="group" aria-label="Hat">
        {Object.entries(HATS).map(([id, name]) => <button key={id} type="button" aria-pressed={hat === id} onClick={() => dress({ hat: id })}>{name}</button>)}
      </div>
    </div>
  );
}

function Site() {
  const [room, setRoom] = useState("top");
  const speaking = useStore((s) => s.speaking);
  const enter = (el: HTMLElement) => {
    setRoom(el.id);
    document.documentElement.dataset.theme = el.dataset.room;
    document.querySelector("meta[name=theme-color]")?.setAttribute("content", el.dataset.room === "light" ? "#f4f4f2" : "#1b1b1a");
  };
  return (
    <>
      <a className="skip" href="#fits">Skip to the content</a>
      <header>
        <a href="#top" className="flex items-center gap-2.5 font-semibold"><Mark size={22} />Fluffin</a>
        <nav aria-label="Main"><a href="#pc">What he does</a><a href="#privacy">Privacy</a><a href={REPO} className="solid">GitHub</a></nav>
        <div className="far" aria-hidden />
      </header>
      <main>
        <section id="top" data-room="dark" data-feel="happy" className="hero">
          <div className="hero-words">
            <h1>{["AI that", "lives on your", "own PC."].map((l, i) => <span key={l} className="clip"><span className="word" style={{ "--i": i } as never}>{l}</span></span>)}</h1>
            <p className="lead">Fluffin is a free Windows app that runs AI models on your computer. Chat, write code, make pictures and talk out loud. No account needed.</p>
            <div className="flex flex-wrap gap-3">
              <a href={REPO} className="btn solid">See it on GitHub</a>
              <button type="button" className="btn" onClick={() => void sayHello()}><Volume2 size={18} />{speaking && room === "top" ? "Shh" : "Hear him talk"}</button>
            </div>
          </div>
          <div className="hero-side"><div data-perch className="perch w-[min(78vw,500px)]" /><p className="small">This is Pombo. You can stroke him.</p></div>
        </section>

        <section id="fits" data-room="dark" data-feel="curious">
          <div className="head"><div><Title>Know what fits before you download it</Title><p className="lead">Models are huge, and most PCs can't run most of them. Fluffin checks your hardware and tells you which ones are worth it.</p></div><div data-perch className="perch w-[min(40vw,230px)]" /></div>
          <Fits />
        </section>

        <section id="call" data-room="dark" data-feel="curious" className="text-center">
          <Title>Call him and just talk</Title>
          <p className="lead mx-auto">He listens, thinks and answers out loud on your own PC. Talk over him and he stops. No recording is kept.</p>
          <CallScene here={room === "call"} />
        </section>

        <section id="pc" data-room="light" data-feel="happy">
          <Title>He can use your PC, if you say yes</Title>
          <p className="lead">Tell him what you want. He finds the window, clicks and types. He asks before he starts, so this one is waiting for you too.</p>
          <Desk here={room === "pc"} />
        </section>

        <section id="code" data-room="light" data-feel="thinking" className="split">
          <div><Title>Code that he runs himself</Title><p className="lead">Ask for a small game or a script. He writes it, runs it, reads the error and fixes it. A 4B model manages simple programs. Tiny ones mostly don't.</p><div data-perch className="perch mt-6 w-[min(52vw,260px)]" /></div>
          <Code here={room === "code"} />
        </section>

        <section id="chats" data-room="dark" data-feel="excited" className="split flip">
          <Chats />
          <div><Title>Delete a chat and he eats it</Title><p className="lead">It's really gone after that. He has never given one back.</p><div data-perch className="perch mt-6 w-[min(56vw,280px)]" /></div>
        </section>

        <section id="more" data-room="dark" data-feel="proud">
          <Lit>He also reads your PDFs, draws pictures, makes short videos if your graphics card can take it, reminds you at six, types what you say, rewrites the email you regret, and learns new tricks from extensions.</Lit>
          <div data-perch className="perch mt-10 ml-auto w-[min(48vw,240px)]" />
        </section>

        <section id="privacy" data-room="light" data-feel="calm">
          <div className="head"><div><Title>One switch and he's offline</Title><p className="lead">No telemetry and no crash reports. These are the places Fluffin talks to, and why. Flip the switch and it talks to none of them.</p></div><div data-perch className="perch w-[min(40vw,220px)]" /></div>
          <Plug />
        </section>

        <section id="dress" data-room="dark" data-feel="happy" className="split">
          <div data-perch className="perch w-[min(80vw,460px)]" />
          <div><Title>Dress him up</Title><p className="lead mb-10">Eight colours and eleven hats. This does nothing useful.</p><Wardrobe /></div>
        </section>

        <section id="get" data-room="dark" data-feel="love" className="last">
          <div data-perch className="perch mx-auto w-[min(64vw,320px)]" />
          <Title>Come and look inside</Title>
          <a href={REPO} className="repo"><b>Fluffin on GitHub</b></a>
          <p className="lead mx-auto">For 64-bit Windows 10 and 11. There is no installer to download yet, so watch the repository to hear when there is one. You can read all of the code, but it is not open source.</p>
          <p className="ends"><a href={`${REPO}/blob/main/docs/GUIDE.md`}>Guide</a><a href={`${REPO}/blob/main/LICENSE`}>Licence</a><a href={`${REPO}/issues`}>Report a problem</a></p>
        </section>
        <Traveller onSection={enter} />
      </main>
      <footer>© 2026 Fluffin. The demos on this page are examples, not a live model.</footer>
      <Snack />
    </>
  );
}

createRoot(document.getElementById("root")!).render(<Site />);
