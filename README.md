# Muse AI

A Windows desktop app that downloads and runs Muse, Meta's open AI models, on your own computer. No account, no subscription, no paid API.

## Install

1. Run `Muse AI_1.0.0_x64-setup.exe`. It installs for your user only and does not ask for administrator rights.
2. Windows may show "Windows protected your PC", because the installer is not signed with a paid certificate. Choose **More info**, then **Run anyway**.
3. If Microsoft Edge WebView2 is missing (it is part of Windows 11 and most Windows 10 systems), the installer downloads it from Microsoft.

Uninstall from **Settings > Apps**. Conversations and settings are kept unless you tick **Delete the application data**. The model folder (`Muse AI\Models` in your user folder, or the one you chose) is never deleted by the uninstaller.

## The models

Muse AI offers the Muse family and nothing else:

| Model | Smallest useful download | Comfortable on |
| --- | --- | --- |
| Muse Glimmer 1.5 (30B) | about 10 to 16 GB | a graphics card with 24 GB, or 32 GB of system memory (much slower: the processor does the work) |
| Muse Glimmer (30B) | about 10 to 17 GB | the same |
| Muse Spark Open (816B) | about 280 GB | servers |

Files come from Meta (`meta-models`), from packagers that leave the models unchanged (`unsloth`, `ggml-org`, `bartowski`, `lmstudio-community`) and from the Ollama library. Edited or "uncensored" copies are left out. Models that are already installed, and GGUF files you import, keep working whatever they are.

**Check your memory first.** On a computer with 16 GB and no large graphics card, every Muse model is rated *Not recommended*: the smallest versions may start, but slowly and with weaker answers.

## First use

1. **Scan this computer.** Muse AI reads the processor, graphics cards, memory, free space and acceleration support. It is read-only and does not open your files.
2. **Add an engine** under *Installed*. An engine is the program that runs a model. You need one of these:
   - **llama.cpp**: press **Install**. Muse AI shows the version, size and source, then downloads the official release from GitHub and checks its SHA-256.
   - **Ollama**: press **Set up** for the link to the official installer. Muse AI finds Ollama once it is installed.
   - **LM Studio**, or another program with an OpenAI-compatible address on your computer, is found when its server runs.
3. **Choose a model** on *Home* or *Muse models*. Before anything is downloaded you see the size, free space, estimated memory and how well it fits.
4. **Chat.** Replies are made on your computer.

You can also import a GGUF file you already have under *Installed*. It stays where it is.

## What the ratings mean

| Rating | Meaning |
| --- | --- |
| Excellent | Fits in graphics memory, or is small enough to be quick on the processor |
| Good | Runs well, with some limits on speed or context |
| Limited | Runs, but expect slow replies or little free memory |
| Not recommended | Does not fit in the memory available for models |

A rating adds up the model file, the memory for the conversation at the chosen context length, and working memory. Versions below about 4 bits are rated one level lower, because their answers are weaker. Ratings are estimates. Use *Benchmarks* to measure the real speed.

## Privacy

- Conversations, settings and results are in a SQLite database in your user profile. They are not sent anywhere.
- There is no telemetry, analytics or crash reporting.
- Muse AI only connects to Hugging Face, Ollama and GitHub, for the catalogue, downloads and update checks. *Settings > Privacy* lists each host, and **Local-only mode** blocks them all.
- Adding an OpenAI-compatible server that is not on this computer sends the messages of chats that use it to that server. The app warns you.

## Known limits

- Ollama has no public catalogue API, so its library is read from the public web page. If that page changes, the app reports an error for that source and keeps the saved list.
- Models that need you to accept terms on Hugging Face cannot be downloaded in the app. Download the GGUF file in your browser and import it.
- "Check for updates" needs a GitHub repository, set in *Settings > Application*.

## Development

Needs Node 22, Rust (stable) and, on Windows, the Visual Studio C++ build tools.

```bash
npm install
npm run tauri dev
```

| Command | What it does |
| --- | --- |
| `npm test` | Interface tests |
| `cargo test -p muse-core` | Core tests, including downloads against a local test server |
| `cargo test -p muse-core --test live -- --ignored` | Real engines and real registries. See the top of `tests/live.rs` |
| `npm run test:e2e` | Drives the built app on Linux. See the top of `tests/e2e/run.mjs` |
| `npm run tauri build` | Builds the installer |
| `python scripts/icons.py` | Redraws the icon and installer pictures |

The design is described in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
