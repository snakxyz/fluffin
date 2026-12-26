// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { updateSettings, useStore } from "../lib/store";
import { api } from "../lib/api";
import { Confirm } from "./ui";

const NO = "pc.no";
export async function mustAsk(text: string): Promise<boolean> {
  if (useStore.getState().settings.usePc || !text.trim() || localStorage.getItem(NO)) return false;
  return api.needsPc(text).catch(() => false);
}

export function PcConfirm({ open, onClose }: { open: boolean; onClose: (yes: boolean) => void }) {
  return (
    <Confirm open={open} title="Let Pombo use your PC?" action="Turn on" onClose={() => { localStorage.setItem(NO, "1"); onClose(false); }} onConfirm={async () => { localStorage.removeItem(NO); onClose(!!(await updateSettings({ usePc: true }))); }}>
      From then on he does it by himself in every chat and call, when you ask for something on your PC. He can see the window in front, click, type and open things. He can also make files in the folder Fluffin, Projects, and write, compile and run programs there. “Open Google” and other plain requests are done at once. For everything else he asks before he starts.
      <span className="mt-3 block">He can get things wrong. A wrong click can send, buy or delete something, and a program he runs has the same rights as you. Watch him. To stop him, press Esc or Stop on his bar, move your mouse while he acts, or say “stop” in a call. Close anything he should not see, such as your bank.</span>
    </Confirm>
  );
}
