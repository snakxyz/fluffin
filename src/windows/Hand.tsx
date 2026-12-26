// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

export function Hand() {
  const [at, setAt] = useState({ how: "off", n: 0 });
  useEffect(() => {
    const off = listen<string>("hand", ({ payload }) => setAt((a) => ({ how: payload, n: payload === "aim" ? a.n + 1 : a.n })));
    return () => void off.then((f) => f());
  }, []);
  if (at.how === "off") return null;
  return <div key={at.n} aria-hidden data-how={at.how} className="mark">{[0, 1, 2, 3].map((i) => <i key={i} style={{ rotate: `${i * 90}deg` }} />)}<b /></div>;
}
