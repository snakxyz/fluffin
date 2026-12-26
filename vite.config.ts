// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] } },
  build: { target: "es2022", chunkSizeWarningLimit: 1200 },
  test: { environment: "jsdom", include: ["tests/ui/**/*.test.{ts,tsx}"], setupFiles: ["tests/ui/setup.ts"], css: false },
});
