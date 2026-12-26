// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { MotionConfig } from "motion/react";
import { Cleanup } from "./components/Cleanup";
import { Snack } from "./components/Snack";
import { useEffect, useRef, type ComponentType, type CSSProperties } from "react";
import { Call } from "./components/Call";
import { VoiceDialog } from "./components/Companion";
import { Compare, CompareBar } from "./components/Compare";
import { DownloadDialog, DownloadsPanel } from "./components/Downloads";
import { Finder } from "./components/Finder";
import { FirstRun } from "./components/Hardware";
import { Intro } from "./components/Intro";
import { ModelDetail } from "./components/ModelDetail";
import { NAV, Palette, Parts, TopBar, tabOf } from "./components/Shell";
import { Pulse } from "./components/brand";
import { Tooltips } from "./components/Tooltip";
import { Notice, Toasts } from "./components/ui";
import { go, startChat, updateSettings, useStore, type Page } from "./lib/store";
import { RemindersDialog, Ringing } from "./components/Reminders";
import { UpdateDialog } from "./components/Updates";
import { talkToType } from "./lib/talk";
import type { Settings } from "./lib/types";
import { Benchmarks } from "./pages/Benchmarks";
import { Chat } from "./pages/Chat";
import { Create } from "./pages/Create";
import { Explore } from "./pages/Explore";
import { Home } from "./pages/Home";
import { Models } from "./pages/Models";
import { Performance } from "./pages/Performance";
import { SettingsPage } from "./pages/Settings";
import { Workspaces } from "./pages/Workspaces";

const PAGES: Record<Page, ComponentType> = { home: Home, explore: Explore, create: Create, models: Models, chat: Chat, workspaces: Workspaces, performance: Performance, benchmarks: Benchmarks, settings: SettingsPage };

export function useAppearance(s: Settings | null) {
  useEffect(() => {
    if (!s) return;
    const root = document.documentElement;
    const light = matchMedia("(prefers-color-scheme: light)");
    const calm = matchMedia("(prefers-reduced-motion: reduce)");
    const apply = () => {
      const theme = s.theme === "system" ? (light.matches ? "light" : "dark") : s.theme;
      root.dataset.animation = calm.matches ? "off" : s.animation;
      if (root.dataset.theme && theme !== root.dataset.theme && root.dataset.animation === "full") {
        root.dataset.fading = "";
        setTimeout(() => delete root.dataset.fading, 240);
      }
      root.dataset.theme = theme;
      root.toggleAttribute("data-simple", s.simple);
    };
    apply();
    light.addEventListener("change", apply);
    calm.addEventListener("change", apply);
    return () => {
      light.removeEventListener("change", apply);
      calm.removeEventListener("change", apply);
    };
  }, [s?.theme, s?.animation]);
  useEffect(() => {
    if (s) getCurrentWebview().setZoom(s.uiScale).catch(() => {});
  }, [s?.uiScale]);
}

function useShortcuts() {
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const s = useStore.getState();
      if (!s.settings?.onboarded) return;
      const k = e.key.toLowerCase();
      const scale = (v: number) => void updateSettings({ uiScale: Math.round(Math.min(1.5, Math.max(0.8, v)) * 10) / 10 });
      if (k === "k") useStore.setState({ palette: !s.palette });
      else if (k === "n") void startChat(null);
      else if (k === ",") go("settings");
      else if (k === "j") useStore.setState({ downloadsOpen: !s.downloadsOpen });
      else if (k === "=" || k === "+") scale(s.settings.uiScale + 0.1);
      else if (k === "-") scale(s.settings.uiScale - 0.1);
      else if (k === "0") scale(1);
      else if (/^[1-7]$/.test(k)) go(NAV[+k - 1]!.id);
      else return;
      e.preventDefault();
    };
    addEventListener("keydown", key);
    return () => removeEventListener("keydown", key);
  }, []);
}

function useBlur(on: boolean) {
  useEffect(() => {
    if (!on) return;
    const root = document.documentElement;
    const hide = () => root.setAttribute("data-hidden", ""), show = () => root.removeAttribute("data-hidden");
    addEventListener("blur", hide);
    addEventListener("focus", show);
    return () => { removeEventListener("blur", hide); removeEventListener("focus", show); show(); };
  }, [on]);
}

export function App() {
  const { ready, fatal, settings, page } = useStore();
  useAppearance(settings);
  useShortcuts();
  useEffect(() => talkToType(), []);
  useBlur(settings?.blurUnfocused ?? false);
  const View = PAGES[page];
  const at = tabOf(page);
  const was = useRef({ at, dir: 1 });
  if (was.current.at !== at) was.current = { at, dir: at > was.current.at ? 1 : -1 };
  const sheet = useStore((s) => !!s.detailKey);
  useEffect(() => { document.documentElement.toggleAttribute("data-sheet", sheet); }, [sheet]);
  if (!ready)
    return (
      <div className="flex h-full flex-col">
        <TopBar bare />
        <div className="flex flex-1 items-center justify-center p-10">{fatal ? <Notice tone="bad">Fluffin could not start: {fatal}</Notice> : <Pulse size={28} className="text-muted" />}</div>
      </div>
    );
  return (
    <MotionConfig reducedMotion={settings.animation === "full" ? "user" : "always"} transition={settings.animation === "off" ? { duration: 0 } : undefined}>
      <div className="flex h-full flex-col">
        <TopBar bare={!settings.onboarded} />
        {settings.onboarded ? (
          <main className="relative min-h-0 flex-1 overflow-hidden">
            <div className="flex h-full flex-col">
              <Parts />
              <div key={page} className="page min-h-0 flex-1" style={{ "--dir": was.current.dir } as CSSProperties}><View /></div>
            </div>
            {page !== "chat" && <CompareBar />}
          </main>
        ) : (
          <div className="min-h-0 flex-1"><FirstRun /></div>
        )}
      </div>
      <DownloadsPanel />
      <ModelDetail />
      <Compare />
      <DownloadDialog />
      <Palette />
      <Toasts />
      <VoiceDialog />
      <Cleanup />
      <Snack />
      <Finder />
      <RemindersDialog />
      <Ringing />
      <UpdateDialog />
      <Call />
      <Tooltips />
      {settings.onboarded && <Intro />}
    </MotionConfig>
  );
}
