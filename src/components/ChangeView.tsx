// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useMemo } from "react";
import { diff } from "../lib/diff";
import type { Change } from "../lib/types";
import { cx } from "./ui";

const LOOK = { same: ["", " ", "text-muted"], gone: ["Removed: ", "-", "bg-bad/12 text-text"], new: ["Added: ", "+", "bg-great/12 text-text"] } as const;

export function ChangeView({ change }: { change: Change }) {
  const { hunks, added, removed } = useMemo(() => diff(change.before, change.after), [change.before, change.after]);
  return (
    <figure className="min-w-0">
      <figcaption className="flex items-baseline gap-3 text-sm"><span className="selectable truncate font-medium">{change.path}</span><span className="tnum shrink-0 text-muted">{change.before == null ? `new file, ${added} ${added === 1 ? "line" : "lines"}` : `${added} added, ${removed} removed`}</span></figcaption>
      <div tabIndex={0} role="group" aria-label={`Change to ${change.path}`} className="selectable mt-2 max-h-80 overflow-auto rounded-lg bg-(--code) py-2 font-mono text-xs leading-relaxed">
        <div className="w-max min-w-full">
          {hunks.map((h, i) => (
            <div key={i}>
              {(i > 0 || h.at > 1) && <p className="px-3 py-1 text-faint">Line {h.at}</p>}
              {h.lines.map((l, n) => <div key={n} className={cx("flex px-3 whitespace-pre", LOOK[l.kind][2])}><span aria-hidden className={cx("w-4 shrink-0 select-none", l.kind === "gone" ? "text-bad" : "text-great")}>{LOOK[l.kind][1]}</span><span className="sr-only">{LOOK[l.kind][0]}</span>{l.text || " "}</div>)}
            </div>
          ))}
          {!hunks.length && <p className="px-3 text-faint">Only line endings differ.</p>}
        </div>
      </div>
    </figure>
  );
}
