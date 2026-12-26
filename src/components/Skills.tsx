// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorText } from "../lib/api";
import { tokens } from "../lib/format";
import { attempt, useStore } from "../lib/store";
import type { FoundSkills, Skill } from "../lib/types";
import { Markdown } from "./Markdown";
import { Button, Confirm, IconButton, Modal, Notice, Panel, Toggle, cx } from "./ui";

const KNOWN = [
  { at: "JuliusBrussee/caveman", name: "Caveman", about: "Very short answers in simple words, so replies finish sooner.", prefer: "caveman" },
  { at: "anthropics/skills", name: "Anthropic's skills", about: "Writing, design and document skills made for Claude.", prefer: "" },
  { at: "GLips/Figma-Context-MCP", name: "Figma", about: "Lets a model read your Figma designs. Needs a Figma key and the internet.", prefer: "" },
];

function Found({ f, prefer, onClose, onProgram }: { f: FoundSkills | null; prefer: string; onClose: () => void; onProgram: (config: string) => void }) {
  const [at, setAt] = useState<string | null>(null);
  const [added, setAdded] = useState<string[]>([]);
  useEffect(() => { const main = prefer || f?.source.split("/").pop(); setAt(f?.skills.find((s) => s.name.toLowerCase() === main?.toLowerCase())?.id ?? f?.skills[0]?.id ?? null); setAdded(f?.skills.filter((s) => s.added).map((s) => s.id) ?? []); }, [f]);
  const s = f?.skills.find((x) => x.id === at);
  const context = useStore((x) => x.settings.defaultContext);
  return (
    <Modal open={!!f} onClose={onClose} width="max-w-4xl" title={f?.source.replace("https://github.com/", "") ?? ""} footer={<><Button variant="ghost" onClick={() => attempt(api.openLink(f!.source))}>Open on GitHub</Button><span className="flex-1" />{s && <Button variant="primary" disabled={added.includes(s.id)} onClick={async () => { if ((await attempt(api.addSkill(s.id).then(() => true), `${s.name} added`))) setAdded([...added, s.id]); }}>{added.includes(s.id) ? "Added" : `Add ${s.name}`}</Button>}</>}>
      {f && <div className="px-7 pb-2">
        <p className="text-muted">Licence: {f.license}. Fluffin read only the text files. Nothing from this project was run.</p>
        {f.programs.length > 0 && <div className="mt-4"><Notice action={<Button onClick={() => onProgram(f.programs[0]!)}>Set it up</Button>}>This project offers a program that gives a model tools. You see exactly what will run before you agree.</Notice></div>}
        {f.skills.length > 0 && <div className="mt-5 grid h-[46vh] grid-cols-[14rem_minmax(0,1fr)] gap-6">
          <ul className="-ml-3 overflow-y-auto">{f.skills.map((x) => <li key={x.id}><button type="button" aria-pressed={x.id === at} onClick={() => setAt(x.id)} className={cx("w-full rounded-lg px-3 py-2 text-left transition-colors", x.id === at ? "bg-raised font-medium" : "text-muted hover:text-text")}><span className="block truncate">{x.name}</span></button></li>)}</ul>
          {s && <div key={s.id} className="appear overflow-y-auto pr-2">
            {s.about && <p>{s.about}</p>}
            <p className={cx("tnum mt-1 text-sm", s.tokens > context * 0.6 ? "text-limited" : "text-faint")}>Takes about {tokens(s.tokens)} tokens of every conversation while it is on.{s.tokens > 1500 && " Long skills make the first answer slower."}</p>
            <div className="mt-4 rounded-lg bg-(--code) px-5 py-4 text-sm"><Markdown text={s.text} /></div>
          </div>}
        </div>}
      </div>}
    </Modal>
  );
}

export function SkillsPanel({ onProgram }: { onProgram: (config: string) => void }) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [bad, setBad] = useState<string | null>(null);
  const [found, setFound] = useState<FoundSkills | null>(null);
  const [prefer, setPrefer] = useState("");
  const [gone, setGone] = useState<Skill | null>(null);
  const mine = useStore((s) => s.skills), offline = useStore((s) => s.settings.localOnly);
  const look = async (at: string, want = "") => {
    setBusy(at);
    setBad(null);
    setPrefer(want);
    try { setFound(await api.lookForSkills(at)); } catch (e) { setBad(errorText(e)); }
    setBusy(null);
  };
  return (
    <>
      <Panel title="From GitHub">
        <form className="flex gap-2 pt-4" onSubmit={(e) => { e.preventDefault(); if (text.trim()) void look(text); }}>
          <input aria-label="GitHub address" className="field w-full" placeholder="https://github.com/owner/project" value={text} onChange={(e) => setText(e.target.value)} />
          <Button type="submit" className="h-9" busy={busy === text && !!text} disabled={!text.trim() || !!busy || offline}>Look inside</Button>
        </form>
        <p className="mt-2 text-sm text-muted">Finds skills, which teach a model a way of working, and extensions, which give it tools.</p>
        {offline && <div className="mt-3"><Notice>Local-only mode is on, so GitHub cannot be reached.</Notice></div>}
        {bad && <div className="mt-3"><Notice tone="bad">{bad}</Notice></div>}
        <div className="mt-3 divide-y divide-line">{KNOWN.map((k) => <div key={k.at} className="flex min-h-14 items-center justify-between gap-8 py-3"><div><p className="font-medium">{k.name}<span className="font-normal text-muted">, by {k.at.split("/")[0]}</span></p><p className="text-sm text-muted">{k.about}</p></div><Button busy={busy === k.at} disabled={!!busy || offline} onClick={() => look(k.at, k.prefer)}>Look inside</Button></div>)}</div>
      </Panel>
      {mine.length > 0 && <Panel title="Your skills"><div className="divide-y divide-line">{mine.map((s) => (
        <div key={s.id} className="flex min-h-14 items-center justify-between gap-8 py-3">
          <div className="min-w-0"><p className="font-medium">{s.name}</p>{s.about && <p className="line-clamp-2 max-w-xl text-sm text-muted">{s.about}</p>}<p className="tnum text-sm text-faint">{tokens(s.tokens)} tokens, {s.source.replace("https://github.com/", "")}, {s.license} licence</p></div>
          <div className="flex shrink-0 items-center gap-2"><IconButton label={`Remove ${s.name}`} onClick={() => setGone(s)}><Trash2 size={15} /></IconButton><Toggle label={s.name} checked={s.enabled} onChange={(on) => attempt(api.enableSkill(s.id, on))} /></div>
        </div>))}</div></Panel>}
      <Found f={found} prefer={prefer} onClose={() => setFound(null)} onProgram={(c) => { setFound(null); onProgram(c); }} />
      <Confirm open={!!gone} title={`Remove ${gone?.name ?? ""}?`} action="Remove skill" danger onClose={() => setGone(null)} onConfirm={async () => { const g = gone!; setGone(null); await attempt(api.removeSkill(g.id), `${g.name} removed`); }}>You can add it again from GitHub.</Confirm>
    </>
  );
}
