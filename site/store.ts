// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { create } from "zustand";
import type { Bite } from "../src/components/Snack";
import type { Feeling } from "../src/lib/face";

interface Site {
  settings: { companion: boolean; fur: string; hat: string };
  toasts: never[];
  snack: Bite | null;
  feeling: Feeling | null;
  speaking: boolean;
}
export const useStore = create<Site>(() => ({ settings: { companion: true, fur: "honey", hat: "none" }, toasts: [], snack: null, feeling: null, speaking: false }));
export const dismissToast = () => {};
export const feel = (feeling: Feeling | null) => useStore.setState({ feeling });
export const dress = (look: Partial<Site["settings"]>) => useStore.setState((s) => ({ settings: { ...s.settings, ...look } }));
