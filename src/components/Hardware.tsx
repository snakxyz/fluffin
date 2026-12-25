import { Check } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useRef } from "react";
import { api } from "../lib/api";
import { bytes, ghz, percent, plain, UNKNOWN } from "../lib/format";
import { hasEngine, scan, setUpComputer, setupEngine, updateSettings, useStore } from "../lib/store";
import type { Backend, Cpu, Drive, Gpu, Hardware, Memory, Stage } from "../lib/types";
import { Pulse } from "./brand";
import { MemoryField, regions } from "./MemoryField";
import { Facts } from "./ModelCard";
import { Voice } from "./Voice";
import { Progress } from "./Progress";
import { Bar, Button, Notice, Panel, Tag, Toggle, cx } from "./ui";

const list = (g: Gpu[]) => (g.length ? g.map((x) => x.name).join(", ") : "No separate graphics card");
const STAGES: [string, string, (d: never) => string][] = [
  ["cpu", "Detecting processor", (d: Cpu) => d.model ?? UNKNOWN],
  ["gpu", "Detecting graphics cards", (d: Gpu[]) => list(d)],
  ["vram", "Checking dedicated graphics memory", (d: Gpu[]) => (d.length ? d.map((g) => bytes(g.vramTotal)).join(", ") : "None")],
  ["memory", "Checking system memory", (d: Memory) => (d.total ? bytes(d.total) : UNKNOWN)],
  ["storage", "Analysing storage", (d: Drive[]) => (d.length ? `${bytes(d.reduce((a, x) => a + x.free, 0))} free on ${d.length} drive${d.length > 1 ? "s" : ""}` : UNKNOWN)],
  ["acceleration", "Checking acceleration support", (d: Backend[]) => d.filter((b) => b.available).map((b) => b.name).join(", ")],
] as [string, string, (d: never) => string][];

const SETUP: Record<string, string> = { plan: "Choosing the right version", runtime: "Adding Microsoft's Visual C++ runtime. Windows asks for permission", check: "Starting it once to check" };
/** What the engine setup is doing right now, in words. */
export function useSetup() {
  const setup = useStore((s) => s.setup), p = useStore((s) => s.installProgress);
  return { ...setup, pct: p?.total ? (p.done / p.total) * 100 : 0, text: !p ? "Starting" : (SETUP[p.step] ?? p.step) + (p.total ? `, ${bytes(p.done)} of ${bytes(p.total)}` : "") };
}

export function ScanProgress({ engine }: { engine?: boolean }) {
  const setup = useSetup();
  const stages = useStore((s) => s.stages);
  const scanning = useStore((s) => s.scanning);
  const done = STAGES.filter(([id]) => stages[id]?.state === "done").length;
  const row = (id: string, label: string, state: Stage["state"] | undefined, result?: string) => (
    <li key={id} className={cx("flex items-center gap-3 py-2 transition-opacity", !state && "opacity-40")}>
      <span className="flex size-5 items-center justify-center">
        {state === "done" ? <motion.span initial={{ scale: 0.4 }} animate={{ scale: 1 }}><Check size={16} className="text-great" /></motion.span> : state === "running" ? <Pulse size={14} className="text-text" /> : <span className="size-1.5 rounded-full bg-faint" />}
      </span>
      <span className="flex-1">{label}</span>
      {result && <motion.span initial={{ opacity: 0, transform: "translateX(8px)" }} animate={{ opacity: 1, transform: "translateX(0px)" }} className="max-w-72 truncate text-right text-sm text-muted" title={result}>{result}</motion.span>}
    </li>
  );
  return (
    <div aria-live="polite">
      <Progress value={setup.state === "running" ? setup.pct : ((done + (done === STAGES.length && !scanning ? 1 : 0)) / 7) * 100} active={scanning || setup.state === "running"} label={setup.state === "running" ? "Engine setup" : "Hardware scan"} height={30} />
      <ul className="mt-4">
        {STAGES.map(([id, label, fmt]) => row(id, label, stages[id]?.state, stages[id]?.state === "done" ? fmt(stages[id].data as never) : undefined))}
        {row("recommend", "Preparing model recommendations", done === STAGES.length ? (scanning ? "running" : "done") : undefined)}
        {engine && row("engine", "Installing the engine", setup.state === "running" ? "running" : setup.state === "done" ? "done" : undefined, setup.state === "running" ? setup.text : setup.state === "done" ? "llama.cpp" : undefined)}
      </ul>
    </div>
  );
}

export function HardwareReport({ h }: { h: Hardware }) {
  const dir = useStore((s) => s.settings.modelsDir);
  const scanning = useStore((s) => s.scanning);
  const rec = h.drives.find((d) => d.recommended);
  const inUse = h.drives.filter((d) => dir.toLowerCase().startsWith(d.mount.toLowerCase())).sort((a, b) => b.mount.length - a.mount.length)[0];
  const sep = dir.includes("\\") ? "\\" : "/";
  const suggested = rec && `${rec.mount.replace(/[\\/]$/, "")}${sep}Muse AI${sep}Models`;
  return (
    <div className="space-y-9">
      {h.notes.map((n) => <Notice key={n}>{n}</Notice>)}
      <div className="grid gap-x-14 gap-y-9 lg:grid-cols-2">
        <Panel title="Processor"><div className="py-4">
          <p className="selectable mb-3 text-lg font-semibold">{h.cpu.model ?? UNKNOWN}</p>
          <Facts rows={[["Manufacturer", h.cpu.vendor ?? UNKNOWN], ["Architecture", h.cpu.arch || UNKNOWN], ["Physical cores", String(h.cpu.physicalCores ?? UNKNOWN)], ["Logical cores", String(h.cpu.logicalCores ?? UNKNOWN)], ["Maximum speed", ghz(h.cpu.maxMhz)], ["Current speed", ghz(h.cpu.currentMhz)]]} />
          <div className="mt-3 flex flex-wrap gap-1">{h.cpu.features.map((f) => <Tag key={f}>{f}</Tag>)}{!h.cpu.features.includes("AVX2") && h.cpu.arch === "x86_64" && <Tag>No AVX2</Tag>}</div>
        </div></Panel>
        <Panel title={h.gpus.length > 1 ? `Graphics (${h.gpus.length} cards)` : "Graphics"}><div className="divide-y divide-line">
          {h.gpus.length === 0 && <p className="py-4 text-muted">No graphics card was found.</p>}
          {h.gpus.map((g) => (
            <div key={g.index} className="py-4">
              <p className="selectable mb-3 text-lg font-semibold">{g.name}</p>
              <Facts rows={[["Manufacturer", g.vendor || UNKNOWN], ["Type", g.kind === "discrete" ? "Separate card" : g.kind === "integrated" ? "Built into the processor" : UNKNOWN], ["Dedicated memory", bytes(g.vramTotal)], ["Shared memory", bytes(g.sharedTotal)], ["Driver", g.driver ?? UNKNOWN], ["Load during scan", percent(g.utilization)]]} />
            </div>
          ))}
        </div></Panel>
        <Panel title="Memory"><div className="py-4">
          <p className="mb-3 text-lg font-semibold">{h.memory.total ? bytes(h.memory.total) : UNKNOWN}</p>
          <Bar value={h.memory.percent} label="Memory in use" />
          <div className="mt-3"><Facts rows={[["In use during scan", `${bytes(h.memory.used)} (${percent(h.memory.percent)})`], ["Available", bytes(h.memory.available)]]} /></div>
        </div></Panel>
        <Panel title="Acceleration"><ul className="divide-y divide-line">
          {h.backends.map((b) => (
            <li key={b.id} className="flex gap-3 py-3">
              <span className={cx("mt-1.5 size-2 shrink-0 rounded-full", b.available ? "bg-great" : "bg-faint")} />
              <div><p className="font-medium">{b.name} <span className="font-normal text-faint">{b.available ? "available" : "not available"}</span></p><p className="text-sm text-muted">{b.detail}</p></div>
            </li>
          ))}
        </ul></Panel>
      </div>
      <Panel title="Storage">
        <ul className="divide-y divide-line">
          {h.drives.length === 0 && <li className="py-4 text-muted">No drives could be read.</li>}
          {h.drives.map((d) => (
            <li key={d.mount} className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto] items-center gap-5 py-3.5">
              <div className="min-w-0"><p className="truncate font-medium">{d.mount} {d.name && d.name !== d.mount && <span className="font-normal text-faint">{d.name}</span>}</p><p className="text-sm text-muted">{d.kind ?? "Unknown type"}, {d.fileSystem || "unknown format"}{d.removable ? ", removable" : ""}</p></div>
              <div><Bar value={((d.total - d.free) / d.total) * 100} label={`${d.mount} used`} /><p className="tnum mt-1 text-sm text-muted">{bytes(d.free)} free of {bytes(d.total)}, room for about {Math.max(0, Math.floor((d.free / 1024 ** 3 - 1) / 16))} Muse models of 16 GB</p></div>
              <span className="w-40 text-right text-sm">{d === inUse ? <span className="text-muted">Models are saved here</span> : d.recommended && suggested ? <Button onClick={() => updateSettings({ modelsDir: suggested })}>Save models here</Button> : null}</span>
            </li>
          ))}
        </ul>
      </Panel>
      <Panel title="System"><div className="py-4"><Facts className="sm:grid-cols-2 sm:gap-x-10" rows={[["Operating system", [h.os.name, h.os.version].filter(Boolean).join(" ") || UNKNOWN], ["Build", h.os.build ?? UNKNOWN], ["Architecture", h.os.arch || UNKNOWN], ...h.os.dependencies.map((d): [string, string] => [d.name, d.status ?? "Not found"])]} /></div></Panel>
      <div className="flex items-center justify-between text-sm text-faint">
        <span>Scanned {new Date(h.scannedAt).toLocaleString()}. Read-only: no files, history or passwords are looked at.</span>
        <Button busy={scanning} onClick={() => scan()}>Rescan hardware</Button>
      </div>
    </div>
  );
}

export function FirstRun() {
  const { hardware: h, scanning, stages, settings, setup, recommendations: recs, runtimes } = useStore();
  const working = scanning || setup.state === "running";
  const started = working || Object.keys(stages).length > 0;
  const ready = !!h && !working;
  const engine = settings.autoSetup && !settings.localOnly;
  const finish = () => updateSettings({ onboarded: true });
  const acc = h?.gpus.filter((g) => g.kind !== "integrated" && (g.vramTotal ?? 0) >= 2 * 1024 ** 3) ?? [];
  // Every finished stage and every bit of the download gives the bars a push.
  const beat = useRef(0);
  const done = Object.values(stages).filter((s) => s.state === "done").length;
  const got = useStore((s) => s.installProgress?.done ?? 0);
  useEffect(() => { beat.current = Math.max(beat.current, 1.2); }, [done]);
  useEffect(() => { if (got) beat.current = Math.min(1.1, beat.current + 0.3); }, [got]);
  const best = recs?.find((r) => ["excellent", "good", "limited"].includes(r.card.pick?.compat.level ?? ""));
  const open = async () => { if (await finish()) useStore.setState({ detailKey: best!.card.key }); };
  const have = runtimes && hasEngine();
  return (
    <div className="flex h-full flex-col overflow-y-auto px-12 pt-6 pb-10">
      <div className="mt-auto">{ready ? <MemoryField regions={regions(h)} model={best?.card.pick?.compat} rows={6} /> : <Voice active={working} beat={beat} height={200} mark />}</div>
      <div className="mt-12 grid gap-x-16 gap-y-8 lg:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)]">
        <div key={String(ready)} className="rise">
          <h1 className="display text-4xl text-balance">{ready ? "This computer is ready" : setup.state === "running" ? "Installing the engine" : "Your own AI, on this computer"}</h1>
          <p className="mt-4 max-w-md text-lg text-muted">{!ready ? (setup.state === "running" ? "llama.cpp runs the models. It comes from its official GitHub page, and every file is checked before use." : "Muse AI looks at your hardware, picks what fits and sets everything up. Nothing about this computer is sent anywhere.")
            : best ? <><span className="mr-2 inline-block h-4 w-1 bg-accent align-[-0.1em]" aria-hidden />{plain(best.card.name)} fits, using about {bytes(best.card.pick?.compat.total)} of its memory.</> : "These bars are its memory. Muse AI rates every Muse model against them."}</p>
          {ready && setup.state === "error" && <div className="mt-5 max-w-lg"><Notice tone="warn" action={<Button onClick={() => void setupEngine()}>Try again</Button>}>The engine could not be installed: {setup.error}</Notice></div>}
          <div className="mt-8 flex flex-wrap gap-2">
            {ready ? <>{best && have ? <><Button variant="primary" onClick={open}>Get {plain(best.card.name)}</Button><Button onClick={finish}>Open Muse AI</Button></> : <Button variant="primary" onClick={finish}>Open Muse AI</Button>}</>
              : <><Button variant="primary" busy={working} onClick={() => void setUpComputer()}>{setup.state === "running" ? "Installing" : started ? "Scanning" : "Set up this computer"}</Button>{setup.state === "running" ? <Button variant="ghost" onClick={() => void api.cancelInstall()}>Cancel</Button> : <Button variant="ghost" onClick={finish} disabled={working}>Skip for now</Button>}</>}
          </div>
          {!started && !ready && <div className="mt-8 flex max-w-md items-center gap-3 text-sm text-muted"><Toggle label="Install the engine" checked={settings.autoSetup} onChange={(autoSetup) => updateSettings({ autoSetup })} /><span>Also install llama.cpp, the free engine that runs the models. If Windows lacks Microsoft's Visual C++ runtime, that is added too.</span></div>}
        </div>
        <div className="min-h-80">{ready ? <Facts className="rise gap-y-3" rows={[["Processor", h.cpu.model ?? UNKNOWN], ["Graphics", list(h.gpus)], ["Memory for models", acc.length ? `${bytes(acc.reduce((a, g) => a + (g.vramTotal ?? 0), 0))} graphics, ${bytes(h.memory.total)} system` : `${bytes(h.memory.total)} system`], ["Free storage", bytes(h.drives.reduce((a, d) => a + d.free, 0))], ["Engine", have ? runtimes!.filter((r) => r.installed || r.running).map((r) => r.name).join(", ") : "Not installed"]]} /> : <ScanProgress engine={engine} />}</div>
      </div>
      <div className="mb-auto" />
    </div>
  );
}
