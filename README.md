# Fluffin

Fluffin runs AI models on your own Windows PC. You can chat, write code, make pictures and talk out loud with Pombo, who is small, yellow and lives in the app. There is no account and nothing to pay, and your chats stay on your computer.

**[Download for Windows](../../releases/latest/download/Fluffin-setup.exe)** (64-bit Windows 10 or 11, 7 MB), or meet him first at **[snakxyz.github.io/fluffin](https://snakxyz.github.io/fluffin/)**.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/pictures/home-light.webp">
  <img src="docs/pictures/home-dark.webp" alt="The home page of Fluffin, with Pombo, the memory of the computer and the model that suits it best">
</picture>

It looks at your hardware first and tells you which models will run well on it, before you download 20 GB of something that won't.

## Pombo

<img src="docs/pictures/call.webp" alt="A voice call with Pombo" width="340" align="right">

Call him and talk. He hears you, answers out loud, and you can interrupt him. Speech is worked out on your PC, and no recording is kept.

He can also use the computer for you. Ask for "open Notepad and write my shopping list" and he looks at the window, clicks and types. He asks before he starts. Press Esc or grab the mouse and he stops.

If you delete a chat, he eats it.

<br clear="right">

![Pombo's bar while he listens and works](docs/pictures/bar.gif)

He sits in this bar while he works in other programs.

## Code and files

Give a chat a folder and the model can read what is in it and suggest changes. You see every line before it is saved, and you can take it back.

<img src="docs/pictures/change.webp" alt="A suggested change to a Python file, shown line by line" width="640">

Ask for a small game or a script and Pombo writes it, runs it, reads the error and tries again. A 4B model manages simple programs. Tiny models mostly don't.

## Also in there

- Thousands of open models from Hugging Face and Ollama, with an honest estimate of how each one runs on your PC
- Pictures with FLUX and Stable Diffusion, short videos with Wan if you have a graphics card for it
- Questions about PDFs, Word files and photos of text
- Reminders, talk-to-type and rewriting marked text in any program
- Extensions (MCP) and skills from GitHub

The [guide](docs/GUIDE.md) explains each of them, including what goes wrong.

## What to know before you use it

- It needs 64-bit Windows 10 or 11.
- The installer is not signed, so Windows warns about it.
- A program Pombo runs for you has the same rights as you do. Read what he asks before you say yes.
- Full-size Wan videos still come out with washed-out colours.
- Calls have been tested with recorded speech, not yet with many real microphones.

No telemetry, no crash reports. The [guide](docs/GUIDE.md#privacy) lists every place Fluffin connects to, and one switch blocks them all.

## Building it

You need Node 22, stable Rust and the Visual Studio C++ build tools.

```bash
npm install
npm run tauri dev
```

`npm run tauri build` makes the installer. `npm test` and `cargo test -p muse-core` run the tests. The interface is React, everything else is Rust with Tauri; [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) shows how it fits together.

## Licence

This is not open source. You can read the code here, but you may not copy, change, sell or republish it, use it in another project or train a model on it without written permission. Copies get reported and taken down, and may lead to legal action. The full terms are in [LICENSE](LICENSE).

Want to use a part of it, or found a copy somewhere? [Open an issue](../../issues).

Parts made by others keep their own licences, listed in [THIRD-PARTY.md](THIRD-PARTY.md).

The pictures above show the real interface with example data.
