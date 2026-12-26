// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));

export default defineConfig({
  root: here("."),
  base: "./",
  plugins: [
    { name: "site-store", enforce: "pre", resolveId: (id) => (id.endsWith("/lib/store") ? here("./store.ts") : null) },
    react(),
    tailwindcss(),
  ],
  build: { target: "es2022", outDir: here("./dist"), emptyOutDir: true, assetsInlineLimit: 0 },
});
