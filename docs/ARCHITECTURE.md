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
  chat.rs             Conversations, streaming, and asking before a tool is used
  media.rs            Pictures and videos
  hearing.rs, voice.rs  Speech to text and text to speech
  skills.rs           Instructions read from GitHub projects
  extensions.rs       MCP client; adds, starts and stops extensions
  perf.rs, bench.rs   Measurements
  db.rs               SQLite
  net.rs              The only way out to the internet
```

## Rules the code keeps

- **One door to the internet.** `net.rs` holds the list of allowed hosts, checks every redirect against it and enforces local-only mode. Engines are reached through a separate client.
- **The window has no power of its own.** The capability file grants window controls and named commands. There is no file system, shell or HTTP permission, and the content security policy blocks all remote content.
- **Repositories are untrusted.** Only model files (GGUF, safetensors) are downloaded. File names are checked before they become paths, hashes are checked before a file gets its final name, and code in a repository is never fetched or run. Replies are shown without raw HTML or remote images.
- **Nothing happens without consent.** `start_download` needs the size the user confirmed and fails if it has changed. llama.cpp is installed by `setup_engine` when `auto_setup` is on, which the first screen states next to a switch. Progress is always visible and it can be cancelled. Microsoft's runtime installer runs only with a valid Microsoft signature, and Windows asks for permission.
- **Tools ask.** `chat.rs` is the only caller of `Extensions::call`, and does so after an answer from the person. Ready-made extensions are installed with `npm ci` from the lock files in `crates/muse-core/extensions`; update a version by changing `package.json` there and making a new lock. A program from a pasted configuration is started only when the command the person confirmed is the one in the text.
- **Engines are owned.** A process Fluffin starts is ended with the app. An Ollama that was already running is left alone.

## Ratings

`needed = model file + context memory + working memory`

Context memory uses the layer and head counts from the file header when it is known, and a typical value for the size when it is not. The interface says which. The total is compared with graphics memory and system memory after the reserves from Settings.

The registry's parameter count describes one file, which can be a helper or the first part of a split model. `catalog/hf.rs` believes it only when it can be the whole model. Otherwise the size comes from the name, or stays unknown.

## Pictures and videos

`media.rs` holds one recipe per supported model: its extra files, the options it needs and the working memory it takes. It runs `sd-cli` from stable-diffusion.cpp for each request and reads the progress from its output. A new model of a supported family needs only a new recipe.

## Calls

`listen.ts` cuts speech out of the microphone, `hearing.rs` turns it into text with whisper.cpp on a private local port, the chat model answers with extensions and skills off, and `speaker.ts` reads the answer sentence by sentence while it is still being written.

## Adding a source or an engine

- Source: add a file in `catalog/` that turns the registry's answer into `ModelEntry`, call it from `refresh`, and add its host to `HOSTS`.
- Engine: implement `Runtime` and add it to the list in `app.rs`. A program with an OpenAI-compatible address needs no code; add its address in Settings.

## Interface

- One shape carries the identity: bars. Three of them make the F of the mark; five upright ones at rest are a maker's badge, and moving they mean a model is at work (`brand.tsx`).
- Memory is always drawn as upright bars to scale (`MemoryField.tsx`, `FitBar.tsx`): short is free, grey is in use, yellow is the model, red does not fit.
- Yellow means "the model" and nothing else: its memory, its speed, its writing. Buttons and selections are black and white.
- The bars above the message box (`Voice.tsx`) rise with each piece of text that arrives. They show real activity, not a loop.
- Pages have open sections on a rule instead of boxes. Only dialogs, menus and fields have a surface.
- One typeface, Mona Sans, with its width axis for titles. JetBrains Mono is for code.
- Entrances and transitions change only `opacity` and `transform`. Charts and the memory picture are drawn on a canvas and stop their loop when nothing moves (`paint.ts`). The Animation setting and the system's reduced-motion setting switch them off.
- Colours, spacing and motion curves are defined once in `styles.css`.

## Web, memory, scans, backup and updates

- `web.rs` reads the plain DuckDuckGo results page and the Wikipedia API. Results are data for the model, marked as such in the prompt; links are checked and only `http` or `https` is kept.
- `memory.rs` finds facts by fixed sentence patterns, not by a model, so nothing is learned that the person cannot see.
- `pc/watch.rs` watches the keyboard and mouse with low-level hooks only while Pombo uses the PC. His own input carries a tag, so any other key, click or move stops him while he acts, and Esc or F9 stop him at any time. `pc::direct` turns plain requests into one step without a model. Both follow ideas from Freefall (MIT, see THIRD-PARTY.md).
- `pc.rs` holds the tools for using the PC, checks every request before it is shown, and turns the screen into a numbered list. `pc/windows.rs` reads it with UI Automation, adds text recognition when a window says little about itself, and sends input with `SendInput`. The shell (`keys.rs`) registers `F9`, minimises Fluffin and shows the sign; without a free `F9` nothing starts. The tools are added only when one of the last messages needs them (`maker::wants_pc`, `maker::wants_files`), since their descriptions cost time on slow computers.
- `maker.rs` compiles and runs code: a fixed list of tools or a program built in the same folder, never a shell, in a job object that is ended with its children on stop. Builds have ten minutes; a program that is still running after 20 seconds is left open for the user and ends with Fluffin.
- The bar (`Ear.tsx`) and the mark for his clicks (`Hand.tsx`) are see-through windows of a fixed size, so nothing is resized while they move. `keys.rs` lets the mouse through everywhere except on the bar itself, and hides both from the pictures a model gets.
- `ocr.rs` uses `Windows.Media.Ocr` and `Windows.Data.Pdf`. Other systems return a clear error.
- `backup.rs` writes a zip with one JSON line per row, without temporary conversations and extensions. Restoring adds rows with unknown ids only.
- `update.rs` reads the latest release, needs a SHA-256 for the installer and refuses a file that differs.

## Testing

`node tests/windows-app.mjs` runs on Windows after a build: it installs the app, opens it, reads scans, replaces marked text in another program and updates the open app. It changes the user profile it runs in, so use it on a build machine.

The tests in `tests/live.rs` use real programs and networks and are skipped by default. They read these variables:

| Variable | Meaning |
| --- | --- |
| `MUSE_LLAMA_SERVER` | Path of `llama-server` |
| `MUSE_GGUF` | A small chat model |
| `MUSE_SPEECH`, `MUSE_HEARD` | A 16 kHz recording, and words it contains |
| `MUSE_IMAGE_MODEL`, `MUSE_PNG_OUT` | A Stable Diffusion 1.5 GGUF, and where to put the picture |

```bash
MUSE_LLAMA_SERVER=/path/llama-server MUSE_GGUF=/path/model.gguf cargo test -p muse-core --test live -- --ignored llamacpp
```

`tests/e2e/run.mjs` drives the built app:

| Variable | Meaning |
| --- | --- |
| `MUSE_E2E_GGUF` | A small chat model to import |
| `MUSE_E2E_BIN` | A folder with `llama-server`, and optionally `ollama` |
| `MUSE_E2E_ONLINE=1` | Also read the live catalogue and start a real download |
| `MUSE_E2E_VOICE` | A folder with the voice files |
| `MUSE_E2E_TOOL_GGUF`, `MUSE_E2E_FILES` | A model that can use tools, and `extensions/files` after `npm ci` |

```bash
xvfb-run -a -s "-screen 0 1400x900x24" npm run test:e2e
```

The strand layout of the companion's fur follows Keinert et al., *Spherical Fibonacci Mapping*, 2015.
