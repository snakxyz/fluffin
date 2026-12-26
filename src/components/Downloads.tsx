// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { Pause, Play, RotateCcw, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useState } from "react";
import { api, errorText } from "../lib/api";
import { bytes, duration } from "../lib/format";
import { attempt, useStore } from "../lib/store";
import type { DownloadPlan, Job } from "../lib/types";
import { CompatPanel } from "./ModelDetail";
import { Facts } from "./ModelCard";
import { Progress } from "./Progress";
import { Button, IconButton, Modal, Notice, Skeleton, cx } from "./ui";

export function DownloadDialog() {
  const want = useStore((s) => s.confirm);
  const [plan, setPlan] = useState<DownloadPlan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const close = () => useStore.setState({ confirm: null });
  useEffect(() => {
    setPlan(null);
    setError(null);
    if (!want) return;
    let on = true;
    api.planDownload(want.key, want.variant, want.context).then((p) => on && setPlan(p), (e) => on && setError(errorText(e)));
    return () => { on = false; };
  }, [want]);
  const start = async () => {
    if (!plan?.size) return;
    setBusy(true);
    const j = await attempt(api.startDownload(plan.key, plan.variant, plan.size), `Downloading ${plan.name}`);
    setBusy(false);
    if (j) useStore.setState({ confirm: null, detailKey: null, downloadsOpen: true });
  };
  const refuse = plan?.blocked ?? (plan?.downloading ? "This version is already in your downloads." : null);
  return (
    <Modal open={!!want} onClose={close} title="Download this model?" footer={
      <>
        <Button onClick={close}>Cancel</Button>
        <Button variant="primary" data-autofocus busy={busy} disabled={!plan || !!refuse} onClick={start}>{plan?.installed ? "Download again" : "Download model"}</Button>
      </>
    }>
      <div className="space-y-5 px-7 py-2">
        {error && <Notice tone="bad">{error}</Notice>}
        {!plan && !error && <Skeleton className="h-52" />}
        {plan && (
          <>
            <Facts className="grid-cols-1" rows={[
              ["Model", plan.name],
              ["Version", plan.variant],
              ["Required storage", <strong key="s" className="font-semibold">{bytes(plan.size)}</strong>],
              ...(plan.parts ?? []).map(([role, repo, size]): [string, string] => [`Includes ${role.toLowerCase()}`, `${bytes(size)}, ${repo}`]),
              ["Available storage", bytes(plan.free)],
              ["Estimated memory use", plan.compat ? bytes(plan.compat.total) : "Unknown"],
              ["Licence", plan.license ?? "Unknown licence"],
              ["Saved in", plan.folder],
            ]} />
            {plan.compat && <div className="border-t border-line pt-5"><CompatPanel compat={plan.compat} /></div>}
            {refuse && <Notice tone="warn">{refuse}</Notice>}
            {plan.installed && !refuse && <Notice>You already have this version.</Notice>}
            {!plan.verifiable && <Notice tone="warn">The registry publishes no checksum for this file, so only its size can be checked.</Notice>}
          </>
        )}
      </div>
    </Modal>
  );
}

const STATE: Record<Job["state"], string> = { queued: "Waiting", downloading: "Downloading", paused: "Paused", verifying: "Checking the files", completed: "Installed", failed: "Failed", cancelled: "Cancelled" };

function Row({ j }: { j: Job }) {
  const pct = j.total ? (j.downloaded / j.total) * 100 : 0;
  const live = !["completed", "cancelled"].includes(j.state);
  return (
    <motion.li layout="position" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="px-5 py-3.5">
      <div className="flex items-center gap-2">
        <div className="min-w-0 flex-1">
          <p className="truncate font-medium" title={`${j.name} ${j.variant}`}>{j.name}</p>
          <p className="truncate text-xs text-faint">{j.variant}</p>
        </div>
        {(j.state === "downloading" || j.state === "queued") && <IconButton label="Pause" onClick={() => attempt(api.pauseDownload(j.id))}><Pause size={15} /></IconButton>}
        {j.state === "paused" && <IconButton label="Resume" onClick={() => attempt(api.resumeDownload(j.id))}><Play size={15} /></IconButton>}
        {j.state === "failed" && <IconButton label="Try again" onClick={() => attempt(api.resumeDownload(j.id))}><RotateCcw size={15} /></IconButton>}
        <IconButton label={live ? "Cancel download" : "Remove from list"} onClick={() => attempt(live ? api.cancelDownload(j.id) : api.dismissDownload(j.id).then(() => useStore.setState((s) => ({ downloads: s.downloads.filter((d) => d.id !== j.id) }))))}><X size={15} /></IconButton>
      </div>
      {live && <div className="mt-2"><Progress value={pct} label={`${j.name} download`} active={j.state === "downloading" || j.state === "verifying"} tone={j.state === "failed" ? "bad" : j.state === "paused" ? "faint" : "accent"} /></div>}
      <p className="tnum mt-1.5 flex justify-between gap-3 text-xs text-muted">
        <span className={cx(j.state === "failed" && "text-bad")}>
          {STATE[j.state]}
          {j.state === "downloading" && j.speed > 0 && `, ${bytes(j.speed)}/s`}
          {j.state === "completed" && j.verified && ", checksum verified"}
        </span>
        <span>{live ? `${bytes(j.downloaded)} of ${bytes(j.total)}${j.etaSeconds != null ? `, ${duration(j.etaSeconds)} left` : ""}` : bytes(j.total)}</span>
      </p>
      {j.error && <p className="selectable mt-1 text-xs text-bad">{j.error}</p>}
    </motion.li>
  );
}

export function DownloadsPanel() {
  const open = useStore((s) => s.downloadsOpen);
  const jobs = useStore((s) => s.downloads);
  return (
    <AnimatePresence>
      {open && (
        <>
          <div className="fixed inset-0 z-30" onClick={() => useStore.setState({ downloadsOpen: false })} />
          <motion.div role="dialog" aria-label="Downloads" initial={{ opacity: 0, transform: "translateY(-10px) scale(0.92)" }} animate={{ opacity: 1, transform: "translateY(0px) scale(1)" }} exit={{ opacity: 0, transition: { duration: 0.1 } }} transition={{ type: "spring", duration: 0.4, bounce: 0.22 }} onKeyDown={(e) => e.key === "Escape" && useStore.setState({ downloadsOpen: false })} className="fixed top-14 right-6 z-30 flex max-h-[70vh] w-104 flex-col origin-top-right rounded-xl bg-raised lift">
            <h2 className="px-5 pt-4 pb-1 text-lg font-semibold tracking-tight">Downloads</h2>
            {jobs.length ? <ul className="overflow-y-auto"><AnimatePresence initial={false}>{jobs.map((j) => <Row key={j.id} j={j} />)}</AnimatePresence></ul> : <p className="px-5 pt-1 pb-5 text-muted">Models you download appear here while they transfer.</p>}
          </motion.div>
        </>
      )}
    </AnimatePresence>
  );
}
