import { listen } from "@tauri-apps/api/event";
import { ArrowUp, ExternalLink, RotateCcw, Square } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Companion } from "../components/Companion";
import { Markdown } from "../components/Markdown";
import { IconButton } from "../components/ui";
import { api, errorText } from "../lib/api";
import { readWish, when } from "../lib/remind";
import { callModel, emptyParams, useStore } from "../lib/store";
import type { Message } from "../lib/types";

const MANNER = "You are Pombo, a small, round, fluffy creature who lives in this computer, and a warm, helpful friend. The person asked you something quickly while doing something else. Answer first, in a few short sentences, unless they ask for more. Answer in their language.";

export function Little() {
  const [text, setText] = useState("");
  const [asked, setAsked] = useState("");
  const [reply, setReply] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const conv = useRef<string | null>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const hide = () => void api.hideLittle().catch(() => {});

  useEffect(() => {
    field.current?.focus();
    const offs = [
      listen("little:open", () => { field.current?.focus(); field.current?.select(); }),
      listen<{ conversationId: string; text: string }>("chat:delta", ({ payload: p }) => { if (p.conversationId === conv.current) setReply((r) => r + p.text); }),
      listen<Message>("chat:done", ({ payload: m }) => {
        if (m.conversationId !== conv.current) return;
        setBusy(false);
        if (m.content) setReply(m.content);
        if (m.status.startsWith("error: ")) setError(m.status.slice(7));
      }),
    ];
    const key = (e: KeyboardEvent) => e.key === "Escape" && hide();
    addEventListener("keydown", key);
    return () => { offs.forEach((o) => void o.then((f) => f())); removeEventListener("keydown", key); };
  }, []);
  useLayoutEffect(() => {
    const b = box.current;
    if (!b) return;
    let last = 0;
    const watch = new ResizeObserver(() => { const h = Math.ceil(b.offsetHeight) + 2; if (h !== last) { last = h; void api.littleHeight(h).catch(() => {}); } });
    watch.observe(b);
    return () => watch.disconnect();
  }, []);

  const ask = async () => {
    const q = text.trim();
    if (!q || busy) return;
    setText(""); setAsked(q); setReply(""); setError(null); setBusy(true);
    try {
      const w = readWish(q);
      if (w) {
        const r = await api.addReminder(w.text, w.at.toISOString(), w.repeat);
        setReply(`I will remind you ${when(r.at)}: ${r.text}${useStore.getState().settings.stay ? "" : ". Keep Muse AI open so I can ring."}`);
        return setBusy(false);
      }
      const model = callModel();
      if (!model) throw new Error("There is no model yet. Open Muse AI and get one first.");
      conv.current ??= (await api.createConversation(model, { ...emptyParams(), systemPrompt: MANNER, thinking: "none" })).id;
      await api.send(conv.current, q, []);
    } catch (e) {
      setBusy(false);
      setError(errorText(e));
    }
  };
  const fresh = () => {
    if (busy && conv.current) void api.stop(conv.current).catch(() => {});
    conv.current = null;
    setBusy(false); setAsked(""); setReply(""); setError(null);
    field.current?.focus();
  };
  return (
    <div className="h-full overflow-hidden border border-line bg-panel">
      <div ref={box} className="flex max-h-[518px] flex-col">
        <div className="flex h-24 shrink-0 items-center gap-3 pr-4 pl-3">
          <Companion size={76} live={busy} reply={reply} typing={!!text} trouble={!!error} />
          <textarea ref={field} rows={1} aria-label="Ask Pombo" placeholder="Ask Pombo anything" value={text} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); void ask(); } }} style={{ outline: "none" }} className="min-w-0 flex-1 resize-none bg-transparent text-xl tracking-tight outline-none placeholder:text-faint" />
          {busy ? <IconButton label="Stop" onClick={() => conv.current && void api.stop(conv.current).catch(() => {})}><Square size={16} /></IconButton> : <IconButton label="Ask" onClick={() => void ask()}><ArrowUp size={18} /></IconButton>}
        </div>
        {(asked || error) && (
          <div className="flex min-h-0 flex-col border-t border-line">
            <div className="selectable min-h-0 overflow-y-auto px-6 py-4" aria-live="polite">
              <p className="mb-2 truncate text-sm text-faint">{asked}</p>
              {error ? <p className="text-bad">{error}</p> : reply ? <Markdown text={reply} /> : <p className="text-muted">Thinking</p>}
            </div>
            <div className="flex shrink-0 justify-end gap-1 px-4 pb-3">
              <IconButton label="Start over" onClick={fresh}><RotateCcw size={16} /></IconButton>
              {conv.current && <IconButton label="Open in Muse AI" onClick={() => void api.openChat(conv.current!).catch((e) => setError(errorText(e)))}><ExternalLink size={16} /></IconButton>}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
