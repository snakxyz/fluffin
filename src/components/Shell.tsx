// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { RemindersButton } from "./Reminders";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Bell, Copy, CornerDownLeft, Download, MessageSquare, Minus, Phone, Plus, ScanLine, Search, Square, Target, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { api } from "../lib/api";
import { go, openModel, scan, startChat, useStore, type Page } from "../lib/store";
import type { Card, Conversation } from "../lib/types";
import { useSetup } from "./Hardware";
import { Glyph, Mark } from "./brand";
import { UpdateButton } from "./Updates";
import { IconButton, LevelBadge, Roll, Segmented, cx } from "./ui";

export const NAV: { id: Page; label: string; parts?: [Page, string][] }[] = [
  { id: "home", label: "Home" },
  { id: "explore", label: "Models", parts: [["explore", "Find"], ["models", "Installed"]] },
  { id: "create", label: "Create" },
  { id: "chat", label: "Chat" },
  { id: "workspaces", label: "Workspaces" },
  { id: "performance", label: "Performance", parts: [["performance", "Live"], ["benchmarks", "Benchmarks"]] },
  { id: "settings", label: "Settings" },
];
export const tabOf = (page: Page) => NAV.findIndex((n) => n.id === page || n.parts?.some(([p]) => p === page));

export function Parts() {
  const page = useStore((s) => s.page);
  const tab = NAV[tabOf(page)];
  return tab?.parts ? <div className="px-8 pt-1"><Segmented label={tab.label} value={page} options={tab.parts} onChange={(p) => go(p)} /></div> : null;
}

function Nav() {
  const page = useStore((s) => s.page);
  const list = useRef<HTMLUListElement>(null);
  const block = useRef<HTMLDivElement>(null);
  const at = tabOf(page);
  useLayoutEffect(() => {
    const place = () => {
      const [ul, li] = [list.current!, list.current!.children[at] as HTMLElement];
      block.current!.style.clipPath = `inset(0 ${ul.clientWidth - li.offsetLeft - li.offsetWidth}px 0 ${li.offsetLeft}px round 8px)`;
    };
    place();
    const ro = new ResizeObserver(place);
    ro.observe(list.current!);
    return () => ro.disconnect();
  }, [at]);
  const item = "flex h-8 items-center px-3 text-sm font-medium whitespace-nowrap";
  return (
    <nav aria-label="Main" className="relative">
      <ul ref={list} className="relative flex">
        {NAV.map(({ id, label }, i) => (
          <li key={id}><button type="button" aria-current={i === at ? "page" : undefined} data-tip={`Ctrl ${i + 1}`} onClick={() => go(id)} className={cx(item, "rounded-lg text-muted transition-colors hover:text-text")}>{label}</button></li>
        ))}
      </ul>
      <div ref={block} aria-hidden className="pointer-events-none absolute inset-0 flex bg-text text-bg transition-[clip-path] duration-420 ease-(--spring)">{NAV.map(({ id, label }) => <span key={id} className={item}>{label}</span>)}</div>
    </nav>
  );
}

function useEngine() {
  const runtimes = useStore((s) => s.runtimes);
  const states = useStore((s) => s.modelStates);
  const busy = Object.values(states).find((s) => s.state === "generating" || s.state === "loading");
  const setup = useSetup();
  if (setup.state === "running") return { busy: true, text: setup.pct ? `Setting up, ${Math.round(setup.pct)}%` : "Setting up", key: "setup" };
  const ready = runtimes?.some((r) => r.running || (r.id === "llamacpp" && r.installed));
  const text = busy ? (busy.state === "loading" ? "Loading a model" : "Writing a reply") : runtimes == null || ready ? "" : setup.state === "error" ? "Setup did not finish" : "Setup needed";
  return { busy: !!busy, text, key: text };
}

function WindowButtons() {
  const [max, setMax] = useState(false);
  const w = useMemo(() => getCurrentWindow(), []);
  useEffect(() => {
    const check = () => void w.isMaximized().then(setMax).catch(() => {});
    check();
    addEventListener("resize", check);
    return () => removeEventListener("resize", check);
  }, [w]);
  const b = "flex h-14 w-11.5 items-center justify-center text-muted transition-colors";
  return (
    <div className="flex self-start">
      <button type="button" aria-label="Minimise" className={cx(b, "hover:bg-raised hover:text-text")} onClick={() => w.minimize()}><Minus size={15} /></button>
      <button type="button" aria-label={max ? "Restore" : "Maximise"} className={cx(b, "hover:bg-raised hover:text-text")} onClick={() => w.toggleMaximize()}>{max ? <Copy size={12} className="-scale-x-100" /> : <Square size={12} />}</button>
      <button type="button" aria-label="Close" className={cx(b, "hover:bg-[#c42b1c] hover:text-[#fff]")} onClick={() => w.close()}><X size={16} /></button>
    </div>
  );
}

export function TopBar({ bare }: { bare?: boolean }) {
  const { downloads, downloadsOpen } = useStore();
  const engine = useEngine();
  const active = downloads.filter((d) => ["downloading", "verifying", "queued"].includes(d.state));
  const [done, total] = active.reduce((a, d) => [a[0] + d.downloaded, a[1] + d.total], [0, 0]);
  const pct = total ? Math.round((done / total) * 100) : 0;
  return (
    <header data-tauri-drag-region className="relative z-10 flex h-14 shrink-0 items-center">
      <button type="button" aria-label={bare ? "Fluffin" : "Home"} data-tip={bare ? undefined : "Home"} onClick={() => !bare && go("home")} className="flex h-14 w-16 shrink-0 items-center justify-center"><Mark size={20} busy={engine.busy} /></button>
      {!bare && (
        <>
          <Nav />
          <div data-tauri-drag-region className="h-full flex-1" />
          {engine.text && <button type="button" onClick={() => go("models")} className="rise tnum mr-2 hidden text-sm whitespace-nowrap text-faint transition-colors hover:text-text lg:block" key={engine.key}>{engine.text}</button>}
          <UpdateButton />
          <IconButton label="Search (Ctrl K)" onClick={() => useStore.setState({ palette: true })}><Search size={16} /></IconButton>
          <RemindersButton />
          <IconButton label={active.length ? `Downloads, ${pct}% done` : "Downloads"} active={downloadsOpen} className="mr-1 w-auto min-w-9 px-2.5" onClick={() => useStore.setState({ downloadsOpen: !downloadsOpen })}>
            <Download size={16} />
            {active.length > 0 && <Roll className="ml-1.5 text-xs font-medium text-text">{`${pct}%`}</Roll>}
          </IconButton>
        </>
      )}
      {bare && <div data-tauri-drag-region className="h-full flex-1" />}
      <WindowButtons />
    </header>
  );
}

interface Item { id: string; group: string; label: string; icon?: React.ReactNode; hint?: React.ReactNode; run: () => void }

export function Palette() {
  const open = useStore((s) => s.palette);
  const [q, setQ] = useState("");
  const [at, setAt] = useState(0);
  const [models, setModels] = useState<Card[]>([]);
  const [chats, setChats] = useState<Conversation[]>([]);
  const listRef = useRef<HTMLUListElement>(null);
  const close = () => useStore.setState({ palette: false });
  useEffect(() => { if (open) setQ(""); }, [open]);
  useEffect(() => {
    if (!open) return;
    setAt(0);
    let on = true;
    const t = setTimeout(async () => {
      const [m, c] = await Promise.all([q.trim() ? api.query({ text: q, pageSize: 6 }).then((r) => r.items, () => []) : [], api.conversations(q).catch(() => [])]);
      if (on) { setModels(m); setChats(c.slice(0, 5)); }
    }, 90);
    return () => { on = false; clearTimeout(t); };
  }, [q, open]);
  const items: Item[] = useMemo(() => {
    const low = q.toLowerCase();
    const act: Item[] = [
      ...NAV.flatMap((n) => [{ id: n.id, group: "Go to", label: n.label, run: () => go(n.id) }, ...(n.parts ?? []).slice(1).map(([id, label]) => ({ id, group: "Go to", label, run: () => go(id) }))]),
      { id: "new", group: "Actions", label: "New conversation", icon: <Plus size={15} className="mx-1 text-faint" />, run: () => void startChat(null) },
      { id: "best", group: "Actions", label: "Find my best model", icon: <Target size={15} className="mx-1 text-faint" />, run: () => useStore.setState({ finder: "" }) },
      { id: "call", group: "Actions", label: "Call Pombo", icon: <Phone size={15} className="mx-1 text-faint" />, run: () => useStore.setState({ calling: true }) },
      { id: "remind", group: "Actions", label: "Reminders", icon: <Bell size={15} className="mx-1 text-faint" />, run: () => useStore.setState({ remindersOpen: true }) },
      { id: "scan", group: "Actions", label: "Rescan hardware", icon: <ScanLine size={15} className="mx-1 text-faint" />, run: () => { go("home"); void scan(); } },
    ].filter((i) => i.label.toLowerCase().includes(low));
    return [
      ...models.map((m) => ({ id: m.key, group: "Models", label: m.name, icon: <Glyph seed={m.creator} size={24} />, hint: m.pick && <LevelBadge level={m.pick.compat.level} />, run: () => openModel(m.key) })),
      ...act,
      ...chats.map((c) => ({ id: c.id, group: "Conversations", label: c.title, icon: <MessageSquare size={15} className="mx-1 text-faint" />, hint: c.snippet ? <span className="max-w-60 truncate text-xs text-faint">{c.snippet}</span> : undefined, run: () => go("chat", { conversationId: c.id }) })),
    ];
  }, [q, models, chats]);
  const pick = (i?: Item) => { if (i) { close(); i.run(); } };
  return (
    <AnimatePresence>
      {open && (
        <div className="fixed inset-0 z-50 flex justify-center pt-24" onClick={close}>
          <motion.div initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0, pointerEvents: "none" }} transition={{ duration: 0.1 }} className="absolute inset-0 bg-[#0006]" />
          <motion.div role="dialog" aria-label="Search" initial={{ opacity: 0, transform: "translateY(-16px) scale(0.95)" }} animate={{ opacity: 1, transform: "translateY(0px) scale(1)" }} exit={{ opacity: 0, transition: { duration: 0.09 } }} transition={{ type: "spring", duration: 0.38, bounce: 0.2 }} onClick={(e) => e.stopPropagation()} className="relative flex max-h-[60vh] w-full max-w-xl flex-col self-start overflow-hidden rounded-xl bg-panel lift">
            <input autoFocus role="combobox" aria-expanded="true" aria-controls="palette" aria-label="Search" value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search models, chats and pages" className="h-16 shrink-0 bg-transparent px-6 text-xl tracking-tight outline-none! placeholder:text-faint"
              onKeyDown={(e) => {
                if (e.key === "Escape") close();
                else if (e.key === "Enter") pick(items[at]);
                else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                  e.preventDefault();
                  const n = (at + (e.key === "ArrowDown" ? 1 : -1) + items.length) % Math.max(1, items.length);
                  setAt(n);
                  listRef.current?.querySelectorAll("[role=option]")[n]?.scrollIntoView({ block: "nearest" });
                }
              }} />
            <ul id="palette" role="listbox" ref={listRef} className="overflow-y-auto px-3 pb-3">
              {items.map((i, n) => (
                <li key={i.group + i.id}>
                  {items[n - 1]?.group !== i.group && <p className="px-3 pt-3 pb-1 text-xs text-faint">{i.group}</p>}
                  <button type="button" role="option" aria-selected={n === at} onMouseMove={() => setAt(n)} onClick={() => pick(i)} className={cx("flex h-10 w-full items-center gap-2.5 rounded-lg px-3 text-left transition-colors duration-75", n === at && "bg-raised")}>
                    {i.icon}<span className="min-w-0 flex-1 truncate">{i.label}</span>{i.hint}{n === at && <CornerDownLeft size={14} className="text-faint" />}
                  </button>
                </li>
              ))}
              {!items.length && <li className="px-3 py-6 text-center text-muted">Nothing matches.</li>}
            </ul>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}
