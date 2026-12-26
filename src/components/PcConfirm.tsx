import { updateSettings } from "../lib/store";
import { Confirm } from "./ui";

export function PcConfirm({ open, onClose, onDone }: { open: boolean; onClose: () => void; onDone?: () => void }) {
  return (
    <Confirm open={open} title="Let Pombo use your PC?" action="Turn on" onClose={onClose} onConfirm={async () => { onClose(); if (await updateSettings({ usePc: true })) onDone?.(); }}>
      When you ask for something on your PC, he can see the window in front, click, type, press keys and open programs, pages and files. Plain requests such as “open Google” or “new tab” are done at once, in any chat. Everything else works in chats where the pointer button is on, and he asks first.
      <span className="mt-3 block">He can get things wrong: a wrong click can send, buy or delete something. Watch him. To stop him, press Esc or Stop on his bar, or just move your mouse while he acts. Close anything he should not see, such as your bank.</span>
    </Confirm>
  );
}
