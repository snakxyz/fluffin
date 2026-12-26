// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { createRoot } from "react-dom/client";
import { App, useAppearance } from "./App";
import { boot, bootEar, bootLittle, useStore } from "./lib/store";
import "./styles.css";
import { Ear } from "./windows/Ear";
import { Hand } from "./windows/Hand";
import { Little } from "./windows/Little";

const small = { "#pombo": [Little, bootLittle], "#ear": [Ear, bootEar], "#hand": [Hand, bootEar] } as const;
const mine: (typeof small)[keyof typeof small] | undefined = small[location.hash as keyof typeof small];
function Small() {
  const settings = useStore((s) => s.settings);
  useAppearance(settings);
  const View = mine?.[0];
  return settings && View ? <View /> : null;
}
if (mine?.[1] === bootEar) document.documentElement.dataset.glass = "";
void (mine?.[1] ?? boot)();
createRoot(document.getElementById("root")!).render(mine ? <Small /> : <App />);
