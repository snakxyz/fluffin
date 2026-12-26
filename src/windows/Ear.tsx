import { listen } from "@tauri-apps/api/event";
import { Mic, MousePointer2 } from "lucide-react";
import { useEffect, useState } from "react";
import { cx } from "../components/ui";

export function Ear() {
  const [state, setState] = useState("listening");
  useEffect(() => { const off = listen<string>("ear:state", ({ payload }) => setState(payload)); return () => void off.then((f) => f()); }, []);
  if (state === "using") return <div role="status" className="flex h-full items-center gap-3 bg-bg px-4 text-sm"><MousePointer2 size={18} className="shrink-0 text-accent" /><span className="leading-tight">Pombo is using your PC.<br />Press F9 to stop him.</span></div>;
  const bad = state.startsWith("!");
  return (
    <div role="status" className="flex h-full items-center gap-3 bg-bg px-4 text-sm">
      <Mic size={18} className={cx("shrink-0", bad ? "text-bad" : state === "listening" ? "animate-pulse text-accent" : "text-faint")} />
      <span className={cx("leading-tight", bad && "text-xs")}>{bad ? state.slice(1) : state === "listening" ? "Listening, let go to write" : "Writing"}</span>
    </div>
  );
}
