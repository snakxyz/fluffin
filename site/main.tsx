// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Download, Volume2 } from "lucide-react";
import { Mark } from "../src/components/brand";
import { Snack } from "../src/components/Snack";
import { css, FURS } from "../src/lib/fur";
import { HATS } from "../src/lib/hats";
import { sayHello, Traveller } from "./pombo";
import { CallScene, Chats, Code, Desk, Fits, Plug, Title } from "./scenes";
import { Pinned, Seam, onScrub, useScrub } from "./scrub";
import { dress, useStore } from "./store";
import { Tour } from "./tour";
import "./site.css";

const HOME = import.meta.env.VITE_OWNER || (location.hostname.endsWith(".github.io") ? location.hostname.split(".")[0] : "");
const REPO = `https://github.com/${HOME ? `${HOME}/fluffin` : "search?q=fluffin"}`;
const GET = HOME ? `${REPO}/releases/latest/download/Fluffin-setup.exe` : REPO;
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

function Header() {
  const [look, setLook] = useState({ light: false, away: false, top: true });
  useEffect(() => {
    let last = scrollY;
    return onScrub(() => {
      const y = scrollY, d = y - last;
      const room = [...document.querySelectorAll<HTMLElement>("[data-room]")].findLast((s) => s.getBoundingClientRect().top <= 36);
      if (Math.abs(d) > 6) last = y;
      setLook((o) => {
        const n = { light: room?.dataset.room === "light", away: y < 80 ? false : d > 6 ? true : d < -6 ? false : o.away, top: y < 8 };
        return n.light === o.light && n.away === o.away && n.top === o.top ? o : n;
      });
    });
  }, []);
  return (
    <header className={look.light ? "light" : ""} data-away={look.away} data-top={look.top}>
      <a href="#top" className="flex items-center gap-2.5 font-semibold"><Mark size={22} />Fluffin</a>
      <nav aria-label="Main"><a href="#pc">What he does</a><a href="#privacy">Privacy</a><a href={REPO}>GitHub</a><a href={GET} className="solid">Download</a></nav>
    </header>
  );
}

function End() {
  const ref = useScrub<HTMLDivElement>("rise");
  return (
    <div ref={ref} className="sign">
      <div data-perch className="perch" />
      <p aria-hidden>{[..."Fluffin"].map((c, i) => <span key={i} style={{ "--i": i } as never}>{c}</span>)}</p>
    </div>
  );
}

function Site() {
  const [room, setRoom] = useState("top");
  const speaking = useStore((s) => s.speaking);
  return (
    <>
      <a className="skip" href="#fits">Skip to the content</a>
      <Header />
      <main>
        <Pinned id="top" length={2.7} feel="happy" className="hero">
          <div className="hero-words">
            <h1>{["AI that lives", "on your own PC"].map((l, i) => <span key={l} className="clip"><span className="word" style={{ "--i": i } as never}>{l}</span></span>)}</h1>
            <p className="lead">Fluffin is a free Windows app for chatting, coding, making pictures and talking out loud. Everything runs on your computer, without an account.</p>
            <div className="hero-do">
              <a href={GET} className="btn solid"><Download size={18} /><span>Download for Windows</span></a>
              <button type="button" className="btn" onClick={() => void sayHello()}><Volume2 size={18} /><span>{speaking && room === "top" ? "Shh" : "Hear him talk"}</span></button>
            </div>
          </div>
          <div className="lift">
            <div data-perch className="perch" />
            <div className="tilt">
              <div className="window">
                <img src="./home-dark.webp" width={1600} height={1025} alt="The Fluffin home page: graphics and system memory as bars, and the best model for this computer" />
                <img src="./home-light.webp" width={1600} height={1025} alt="" className="lightside" />
              </div>
            </div>
          </div>
          <div className="hero-says" aria-hidden><p>This is the real app.</p><p>It has a light side too.</p></div>
        </Pinned>

        <section id="fits" data-room="dark" data-feel="curious"><div className="in">
          <div className="head"><div><Title>Know what fits before you download it</Title><p className="lead">Most PCs can't run most models. Fluffin checks your hardware and tells you which ones are worth it.</p></div><div data-perch className="perch w-[min(40vw,230px)]" /></div>
          <Fits />
        </div></section>

        <section id="call" data-room="dark" data-feel="curious" className="text-center"><div className="in">
          <Title>Call him and just talk</Title>
          <p className="lead mx-auto">He listens, thinks and answers out loud. Talk over him and he stops. No recording is kept.</p>
          <CallScene here={room === "call"} />
        </div></section>

        <section id="pc" data-room="light" data-feel="happy" className="light"><Seam /><div className="in">
          <div className="pair"><Title>He can use your PC, if you say yes</Title><p className="lead">He finds the window, clicks and types. He asks before he starts, so this one is waiting for you too.</p></div>
        </div><Desk here={room === "pc"} /></section>

        <section id="code" data-room="light" data-feel="thinking" className="light"><div className="in split">
          <div><Title>Code that he runs himself</Title><p className="lead">He writes it, runs it, reads the error and fixes it. A 4B model manages simple programs like this one. Tiny ones mostly don't.</p><div data-perch className="perch mt-6 w-[min(52vw,250px)]" /></div>
          <Code here={room === "code"} />
        </div></section>

        <section id="chats" data-room="dark" data-feel="excited"><Seam /><div className="in split flip">
          <Chats />
          <div><Title>Delete a chat and he eats it</Title><p className="lead">It's really gone after that. He has never given one back.</p><div data-perch className="perch mt-6 w-[min(56vw,280px)]" /></div>
        </div></section>

        <Tour />

        <section id="privacy" data-room="light" data-feel="calm" className="light"><div className="in">
          <div className="head"><div><Title>One switch and he's offline</Title><p className="lead">No telemetry and no crash reports. These are the places Fluffin talks to, and why. Flip the switch and it talks to none of them.</p></div><div data-perch className="perch w-[min(40vw,220px)]" /></div>
          <Plug />
        </div></section>

        <section id="dress" data-room="dark" data-feel="happy"><Seam /><div className="in split">
          <div data-perch className="perch w-[min(80vw,460px)]" />
          <div><Title>Dress him up</Title><p className="lead mb-10">Eight colours and eleven hats. This does nothing useful.</p><Wardrobe /></div>
        </div></section>

        <section id="get" data-room="dark" data-feel="love" className="last"><div className="in">
          <Title>Bring him home</Title>
          <p className="lead mx-auto">Free, for 64-bit Windows 10 and 11. The installer is 7 MB, and you pick the models afterwards.</p>
          <a href={GET} className="btn solid big"><Download size={21} /><span>Download for Windows</span></a>
          <p className="small mx-auto mt-5 max-w-[34em]">Windows may say “Windows protected your PC”, because the installer is not signed. Choose More info, then Run anyway. You can read all of the code on GitHub first. It is not open source.</p>
          <p className="ends"><a href={REPO}>Fluffin on GitHub</a><a href={`${REPO}/blob/main/docs/GUIDE.md`}>Guide</a><a href={`${REPO}/blob/main/LICENSE`}>Licence</a><a href={`${REPO}/issues`}>Report a problem</a></p>
        </div><End /></section>
        <Traveller onSection={(el) => setRoom(el.id)} />
      </main>
      <footer>© 2026 Fluffin. The demos on this page are examples, not a live model.</footer>
      <Snack />
    </>
  );
}

createRoot(document.getElementById("root")!).render(<Site />);
