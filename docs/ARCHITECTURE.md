# Architecture

```
src/                  React interface. Talks to Rust only through src/lib/api.ts
src-tauri/            Window, permissions, dialogs, notifications, one command per action
crates/muse-core/     Everything else. No window code, so it can be tested alone
  hardware/           Read-only detection. Unknown values stay unknown
  compat.rs           Memory estimate and rating
  catalog/            Registries, search, recommendations
  downloads.rs        Queue, resume, checksums
  runtime/            Engines behind one Runtime trait
  chat.rs             Conversations and streaming
  perf.rs, bench.rs   Measurements
  db.rs               SQLite
  net.rs              The only way out to the internet
```

## Rules the code keeps

- **One door to the internet.** `net.rs` holds the list of allowed hosts, checks every redirect against it and enforces local-only mode. Engines are reached through a separate client.
- **The window has no power of its own.** The capability file grants window controls and named commands. There is no file system, shell or HTTP permission, and the content security policy blocks all remote content.
- **Repositories are untrusted.** Only GGUF files are downloaded. File names are checked before they become paths, hashes are checked before a file gets its final name, and code in a repository is never fetched or run. Replies are shown without raw HTML or remote images.
- **Nothing happens without consent.** `start_download` needs the size the user confirmed and fails if it has changed. Engines are installed only after a dialog that shows the source.
- **Engines are owned.** A process Muse AI starts is ended with the app. An Ollama that was already running is left alone.

## Ratings

`needed = model file + context memory + working memory`

Context memory uses the layer and head counts from the file header when it is known, and a typical value for the size when it is not. The interface says which. The total is compared with graphics memory and system memory after the reserves from Settings.

The registry's parameter count describes one file, which can be a helper or the first part of a split model. `catalog/hf.rs` believes it only when it can be the whole model. Otherwise the size comes from the name, or stays unknown.

## Adding a source or an engine

- Source: add a file in `catalog/` that turns the registry's answer into `ModelEntry`, call it from `refresh`, and add its host to `HOSTS`.
- Engine: implement `Runtime` and add it to the list in `app.rs`. A program with an OpenAI-compatible address needs no code; add its address in Settings.

## Interface

- One shape carries the identity: five upright bars. As an M it is the mark, at rest a maker's badge, moving it means a model is at work (`brand.tsx`).
- Memory is always drawn as cells to scale (`MemoryField.tsx`, `FitBar.tsx`).
- Entrances and transitions change only `opacity` and `transform`. Charts and the memory picture are drawn on a canvas and stop their loop when nothing moves (`paint.ts`). The Animation setting and the system's reduced-motion setting switch them off.
- Colours, spacing and motion curves are defined once in `styles.css`.
