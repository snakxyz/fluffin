// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { useEffect, useState } from "react";
import { keyLabel, readKey } from "../lib/keys";
import { Button } from "./ui";

export function KeyField({ label, value, onSave }: { label: string; value: string | null; onSave: (k: string | null) => void }) {
  const [wait, setWait] = useState(false);
  useEffect(() => {
    if (!wait) return;
    const down = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setWait(false);
      const k = readKey(e);
      if (!k) return;
      setWait(false);
      if (k !== value) onSave(k);
    };
    const away = () => setWait(false);
    addEventListener("keydown", down, true);
    addEventListener("blur", away);
    return () => { removeEventListener("keydown", down, true); removeEventListener("blur", away); };
  }, [wait, value, onSave]);
  return (
    <>
      {value && !wait && <Button variant="ghost" onClick={() => onSave(null)}>Turn off</Button>}
      <Button aria-label={`${label}: ${wait ? "press the new keys" : value ? keyLabel(value) : "off, choose keys"}`} className="min-w-40" onClick={() => setWait(!wait)}>{wait ? "Press the new keys" : value ? keyLabel(value) : "Choose keys"}</Button>
    </>
  );
}
