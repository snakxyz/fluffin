import { getCurrentWindow } from "@tauri-apps/api/window";
import { Activity, Boxes, Compass, Copy, Download, Gauge, House, MessageSquare, Minus, Plus, ScanLine, Search, Settings as Cog, Square, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api } from "../lib/api";
import { bytes } from "../lib/format";
import { go, openModel, scan, startChat, useStore, type Page } from "../lib/store";
import type { Card, Conversation } from "../lib/types";
import { Glyph, Mark, Pulse } from "./brand";
import { IconButton, LevelBadge, cx } from "./ui";

export const NAV: { id: Page; label: string; icon: typeof House }[] = [
  { id: "home", label: "Home", icon: House },
  { id: "explore", label: "Explore models", icon: Compass },
  { id: "models", label: "My models", icon: Boxes },
  { id: "chat", label: "Chat", icon: MessageSquare },
  { id: "performance", label: "Performance", icon: Activity },
  { id: "benchmarks", label: "Benchmarks", icon: Gauge },
  { id: "settings", label: "Settings", icon: Cog },
];

export function Sidebar() {
  const page = useStore((s) => s.page);
  const runtimes = useStore((s) => s.runtimes);
  const states = useStore((s) => s.modelStates);
  const busy = Object.values(states).find((s) => s.state === "generating" || s.state === "loading");
  const engine = runtimes?.filter((r) => r.running || (r.id === "llamacpp" && r.installed)) ?? [];
  return (
    <nav aria-label="Main" className="flex w-52 shrink-0 flex-col px-2.5 pb-3">
      <ul className="relative">
        <span aria-hidden className="absolute inset-x-0 top-0 h-9 rounded-md bg-(--pill) shadow-[inset_0_1px_0_var(--edge)] transition-transform duration-260 ease-(--ease)" style={{ transform: `translate3d(0, ${NAV.findIndex((n) => n.id === page) * 38}px, 0)` }} />
        {NAV.map(({ id, label, icon: Icon }, i) => (
          <li key={id} className="mb-0.5">
            <button type="button" aria-current={page === id ? "page" : undefined} onClick={() => go(id)} className={cx("relative group flex h-9 w-full items-center gap-2.5 rounded-md px-2.5 text-left transition-colors", page === id ? "font-medium text-text" : "text-muted hover:text-text")}>
              <Icon size={16} strokeWidth={1.75} className={cx("relative transition-colors", page === id ? "text-accent" : "text-faint group-hover:text-text")} />
              <span className="relative flex-1">{label}</span>
              <kbd aria-hidden className="relative font-sans text-xs text-faint opacity-0 transition-opacity group-hover:opacity-100">{i + 1}</kbd>
            </button>
          </li>
        ))}
      </ul>
      <div className="flex-1" />
      <button type="button" onClick={() => go("settings", { settingsTab: "performance" })} className="rounded-md px-2.5 py-2 text-left text-sm hover:bg-raised">
        <span className="flex items-center gap-2">
          {busy ? <Pulse size={12} className="-mx-0.5 text-accent" /> : <span className={cx("size-2 rounded-full", engine.length ? "bg-great" : "bg-limited")} />}
          {busy ? (busy.state === "loading" ? "Loading a model" : "Writing a reply") : runtimes == null ? "Checking engines" : engine.length ? "Engine ready" : "No engine ready"}
        </span>
        <span className="block truncate pl-4 text-xs text-faint">{engine.map((e) => e.name).join(", ") || "Set one up to run models"}</span>
      </button>
    </nav>
  );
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
  const b = "flex h-10 w-11.5 items-center justify-center text-muted transition-colors";
  return (
    <div className="flex self-start">
      <button type="button" aria-label="Minimise" className={cx(b, "hover:bg-raised hover:text-text")} onClick={() => w.minimize()}><Minus size={15} /></button>
      <button type="button" aria-label={max ? "Restore" : "Maximise"} className={cx(b, "hover:bg-raised hover:text-text")} onClick={() => w.toggleMaximize()}>{max ? <Copy size={12} className="-scale-x-100" /> : <Square size={12} />}</button>
      <button type="button" aria-label="Close" className={cx(b, "hover:bg-[#c42b1c] hover:text-[#fff]")} onClick={() => w.close()}><X size={16} /></button>
    </div>
  );
}

export function TopBar({ bare }: { bare?: boolean }) {
  const { page, hardware: h, downloads, downloadsOpen, scanning } = useStore();
  const active = downloads.filter((d) => ["downloading", "verifying", "queued"].includes(d.state));
  const [done, total] = active.reduce((a, d) => [a[0] + d.downloaded, a[1] + d.total], [0, 0]);
  const pct = total ? Math.round((done / total) * 100) : 0;
  const gpu = h?.gpus.filter((g) => g.kind !== "integrated").sort((a, b) => (b.vramTotal ?? 0) - (a.vramTotal ?? 0))[0];
  return (
    <header data-tauri-drag-region className="flex h-12 shrink-0 items-center">
      <div data-tauri-drag-region className="flex w-52 shrink-0 items-center gap-2.5 pl-4.5 font-semibold tracking-tight"><Mark />Muse AI</div>
      {!bare && (
        <>
          <h1 data-tauri-drag-region className="w-40 shrink-0 pl-1 text-muted">{NAV.find((n) => n.id === page)?.label}</h1>
          <button type="button" onClick={() => useStore.setState({ palette: true })} className="mx-auto flex h-8 w-full max-w-sm items-center gap-2 rounded-md border border-line bg-bg px-2.5 text-sm text-faint transition-colors hover:bg-panel hover:text-muted">
            <Search size={14} />Search models, chats and pages<kbd className="ml-auto font-sans text-xs">Ctrl K</kbd>
          </button>
          <button type="button" onClick={() => go("home", { })} data-tip="Hardware found on this computer" className="ml-4 hidden max-w-60 truncate rounded px-2 py-1 text-sm text-muted hover:bg-raised md:block">
            {scanning ? "Scanning hardware" : h ? (gpu ? `${gpu.name.replace(/^NVIDIA GeForce |^AMD Radeon /, "")}, ${bytes(gpu.vramTotal)}` : `${bytes(h.memory.total)} RAM, no GPU`) : "Hardware not scanned"}
          </button>
          <IconButton label={active.length ? `Downloads, ${pct}% done` : "Downloads"} active={downloadsOpen} className="relative ml-1 w-auto min-w-8 px-2" onClick={() => useStore.setState({ downloadsOpen: !downloadsOpen })}>
            <Download size={16} className={cx(active.length > 0 && "text-accent")} />
            {active.length > 0 && <span className="tnum ml-1.5 text-xs">{pct}%</span>}
          </IconButton>
          <IconButton label="Settings" className="mr-1" onClick={() => go("settings")}><Cog size={16} /></IconButton>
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
      ...NAV.map((n) => ({ id: n.id, group: "Go to", label: n.label, icon: <n.icon size={15} className="mx-1 text-faint" />, run: () => go(n.id) })),
      { id: "new", group: "Actions", label: "New conversation", icon: <Plus size={15} className="mx-1 text-faint" />, run: () => void startChat(null) },
      { id: "scan", group: "Actions", label: "Rescan hardware", icon: <ScanLine size={15} className="mx-1 text-faint" />, run: () => { go("home"); void scan(); } },
    ].filter((i) => i.label.toLowerCase().includes(low));
    return [
      ...models.map((m) => ({ id: m.key, group: "Models", label: m.name, icon: <Glyph seed={m.creator} size={24} />, hint: m.pick && <LevelBadge level={m.pick.compat.level} />, run: () => openModel(m.key) })),
      ...(q.trim() ? [{ id: "all", group: "Models", label: `Search all models for "${q.trim()}"`, run: () => go("explore", { exploreText: q.trim() }) }] : []),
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
          <motion.div role="dialog" aria-label="Search" initial={{ opacity: 0, transform: "translateY(-10px) scale(0.985)" }} animate={{ opacity: 1, transform: "translateY(0px) scale(1)" }} exit={{ opacity: 0, transition: { duration: 0.09 } }} transition={{ duration: 0.2, ease: [0.22, 0.8, 0.24, 1] }} onClick={(e) => e.stopPropagation()} className="relative flex max-h-[60vh] w-full max-w-xl flex-col self-start overflow-hidden rounded-xl border border-line bg-panel lift">
            <input autoFocus role="combobox" aria-expanded="true" aria-controls="palette" aria-label="Search" value={q} onChange={(e) => setQ(e.target.value)} placeholder="Search models, chats and pages" className="h-12 shrink-0 border-b border-line bg-transparent px-4 text-lg outline-none! placeholder:text-faint"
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
            <ul id="palette" role="listbox" ref={listRef} className="overflow-y-auto p-1.5">
              {items.map((i, n) => (
                <li key={i.group + i.id}>
                  {items[n - 1]?.group !== i.group && <p className="px-2.5 pt-2 pb-1 text-xs text-faint">{i.group}</p>}
                  <button type="button" role="option" aria-selected={n === at} onMouseMove={() => setAt(n)} onClick={() => pick(i)} className={cx("flex h-9 w-full items-center gap-2.5 rounded-md px-2 text-left", n === at && "bg-raised")}>
                    {i.icon}<span className="min-w-0 flex-1 truncate">{i.label}</span>{i.hint}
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
