import { Check, Copy } from "lucide-react";
import { memo, useEffect, useRef, useState, type ReactNode } from "react";
import ReactMarkdown from "react-markdown";
import rehypeHighlight from "rehype-highlight";
import remarkGfm from "remark-gfm";
import { api } from "../lib/api";
import { still } from "../lib/paint";
import { attempt } from "../lib/store";

export function CopyButton({ text, label = "Copy" }: { text: () => string; label?: string }) {
  const [done, setDone] = useState(false);
  const copy = async () => {
    if ((await attempt(navigator.clipboard.writeText(text()).then(() => true))) !== true) return;
    setDone(true);
    setTimeout(() => setDone(false), 1400);
  };
  return (
    <button type="button" onClick={copy} className="inline-flex items-center gap-1 rounded px-1.5 py-1 text-xs text-muted hover:bg-raised hover:text-text">
      {done ? <Check size={13} /> : <Copy size={13} />}
      {done ? "Copied" : label}
    </button>
  );
}

function CodeBlock({ children }: { children?: ReactNode }) {
  const ref = useRef<HTMLPreElement>(null);
  const cls = (children as { props?: { className?: string } } | undefined)?.props?.className ?? "";
  const lang = /language-([\w+#-]+)/.exec(cls)?.[1] ?? "text";
  return (
    <div className="overflow-hidden rounded-lg border border-line bg-(--code)">
      <div className="flex items-center justify-between border-b border-line py-0.5 pr-1 pl-3 text-xs text-faint">
        {lang}
        <CopyButton text={() => ref.current?.textContent ?? ""} label="Copy code" />
      </div>
      <pre ref={ref} className="selectable overflow-x-auto p-3 font-mono text-xs leading-relaxed">{children}</pre>
    </div>
  );
}

/** Model output is untrusted: raw HTML is not rendered, images are not fetched, links open in the browser. */
const Block = memo(function Block({ text }: { text: string }) {
  return (
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[[rehypeHighlight, { detect: false, ignoreMissing: true }]]}
        components={{
          pre: ({ children }) => <CodeBlock>{children}</CodeBlock>,
          a: ({ href, children }) => (
            <a href={href} title={href} onClick={(e) => { e.preventDefault(); if (href) void attempt(api.openLink(href)); }}>
              {children}
            </a>
          ),
          img: ({ alt, src }) => <span className="text-faint">[image: {alt || String(src ?? "")}]</span>,
        }}
      >
        {text}
      </ReactMarkdown>
  );
});

/**
 * Split at blank lines outside code, so a growing reply only re-renders its last part.
 * Anything that reaches across blank lines (lists, quotes, link definitions) stays together.
 */
export function blocks(text: string): string[] {
  if (/^ {0,3}\[[^\]]+\]:/m.test(text)) return [text];
  const out: string[] = [];
  let cur = "", fence = "";
  for (const line of text.split(/(?<=\n)/)) {
    const f = /^ {0,3}(`{3,}|~{3,})/.exec(line)?.[1];
    if (f && !fence) fence = f;
    else if (f && f[0] === fence[0] && f.length >= fence.length && line.trim() === f) fence = "";
    if (!fence && !f && /\n\s*\n$/.test(cur) && /^[^\s\-*+>\d|]/.test(line)) {
      out.push(cur);
      cur = "";
    }
    cur += line;
  }
  return cur ? [...out, cur] : out;
}

export const Markdown = memo(function Markdown({ text }: { text: string }) {
  return <div className="md selectable">{blocks(text).map((b, i) => <Block key={i} text={b} />)}</div>;
});

/** Engines send words in bursts. Letting them out at a steady pace makes the reply read smoothly. */
export function LiveMarkdown({ text, live }: { text: string; live: boolean }) {
  const [n, setN] = useState(still() ? text.length : 0);
  const goal = useRef(text.length);
  goal.current = text.length;
  useEffect(() => {
    let at = n, id = 0, last = performance.now(), drawn = Math.floor(at);
    const step = (now: number) => {
      const behind = goal.current - at;
      at = still() ? goal.current : Math.min(goal.current, at + Math.max(behind * 0.007, 0.03) * Math.min(64, now - last));
      last = now;
      if (Math.floor(at) !== drawn) setN((drawn = Math.floor(at)));
      id = requestAnimationFrame(step);
    };
    id = requestAnimationFrame(step);
    return () => cancelAnimationFrame(id);
  }, []);
  // Never cut a character that takes two units in half.
  const cut = n < text.length && /[\uD800-\uDBFF]/.test(text[n - 1] ?? "") ? n - 1 : n;
  return <div className={live || n < text.length ? "writing" : undefined}><Markdown text={text.slice(0, cut)} /></div>;
}
