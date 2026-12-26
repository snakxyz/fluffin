# Fluffin

A Windows app that finds, downloads and runs AI models on your own computer: chat, coding, pictures, short videos and voice calls. No account, no subscription, no paid API.

## Install

1. Run `Fluffin_1.1.0_x64-setup.exe`. It installs for your user only and does not ask for administrator rights.
2. Windows may show "Windows protected your PC", because the installer is not signed with a paid certificate. Choose **More info**, then **Run anyway**.
3. If Microsoft Edge WebView2 is missing (it is part of Windows 11 and most Windows 10 systems), the installer downloads it from Microsoft.

Uninstall from **Settings > Apps**. Conversations and settings are kept unless you tick **Delete the application data**. The model folder (`Fluffin\Models` in your user folder, or the one you chose) is never deleted by the uninstaller.

Fluffin was called Muse AI before. The installer removes the old program and keeps your conversations and settings. If you have a `Muse AI\Models` folder, Fluffin keeps using it.

## The models

*Models* lists thousands of open models from Hugging Face and the Ollama library: Qwen, Gemma, Llama, Muse, DeepSeek, Mistral, Phi, FLUX, Stable Diffusion, Wan and many more. Filter by purpose, fit, size, licence and precision, or search Hugging Face directly.

**Find my best model** on *Home* asks what you need, scans the computer and ranks the models that run well on it, with the reasons. Nothing is downloaded before you confirm.

Pictures and videos are made in *Create*. These need their own models:

| Kind | Models with a built-in setup |
| --- | --- |
| Pictures | Stable Diffusion 1.5, FLUX.2 klein 4B, Z-Image Turbo, Qwen-Image 2.1 Turbo |
| Videos | Wan 2.1 1.3B, Wan 2.2 5B |

Videos need a graphics card with its own memory. Without one they can take hours.

## First use

1. **Set up this computer.** One button does two things, and shows each step:
   - It reads the processor, graphics cards, memory, free space and acceleration support. This is read-only and does not open your files.
   - It installs **llama.cpp**, the program that runs the models. Fluffin picks the official build for your hardware from GitHub and checks its SHA-256. If Windows lacks Microsoft's Visual C++ runtime, that is downloaded from Microsoft, its signature is checked, and Windows asks for your permission. A switch under the button turns this off. If it is missing later, it is installed again on start (*Settings > Performance*).
2. **Other programs are optional.** *Models > Installed* links to **Ollama**. **LM Studio**, or another program with an OpenAI-compatible address on your computer, is found when its server runs.
3. **Choose a model** with *Find my best model* or on *Models*. Before anything is downloaded you see the size, free space, estimated memory and how well it fits.
4. **Chat.** Replies are made on your computer. You can attach pictures, or a video (MP4 with H.264, or WebM): Fluffin takes 8 pictures from it and shows the model those, without sound.

## Workspaces

A workspace is a folder on your computer with its own chats, model and instructions. The model can list, search and read the text files in it, and suggest changes. Each change is shown line by line and is saved only when you press *Save change*; *Undo this change* puts the old text back, as long as nothing else has changed the file since.

- Nothing outside the folder can be reached, not even through links. Whole drives, your whole user folder and system folders cannot be chosen.
- Files up to 256 KB are read. The model cannot run programs or delete files.
- Removing a workspace leaves the folder alone and keeps its chats.
- The model must support tools, and small models often get changes wrong. Read each change before you save it.

## Pombo

Pombo is the fluffy one on *Home* and in chats. His face follows what the model does and the words in its reply; this is acting from keywords and punctuation, not real feelings. He walks, dozes off when you are away, and reacts when you stroke or click him.

He talks in calls and when you click him, in 31 languages, with [Supertonic 3](https://huggingface.co/Supertone/supertonic-3), which runs on the processor of your computer. The voice is optional: Fluffin asks before it downloads the files (about 460 MB, pinned versions, checksums verified). The model has an OpenRAIL-M licence with use restrictions. Everything is under *Settings > Companion*.

Typed chats stay silent unless you turn on *Read chat replies aloud*.

**Call Pombo** starts a voice call. It uses your usual model if that is quick on this computer, and otherwise the best quick one you have; you can choose one under *Settings > Pombo*. He listens with [whisper.cpp](https://github.com/ggml-org/whisper.cpp), thinks with your chat model and answers aloud; talk over him to interrupt. The first call asks before it downloads his hearing (about 60 MB). Sound is worked out in memory on this computer and never stored; the text of a call is kept as a conversation.

**Ask Pombo anywhere:** `Ctrl + Shift + Space` opens his small window over any program. Change or turn off the keys under *Settings > Pombo*.

**Talk to type** is off until you choose keys for it. Hold them and speak; when you let go, your words are typed where the cursor is. The microphone is on only while you hold the keys, the speech is turned into text on this computer, and line breaks are never typed, so nothing is sent by accident. It uses the same hearing files as calls. It cannot type into programs that run as administrator, because Windows does not allow that.

**Reminders:** write "remind me at 6 to call mom" in a chat, say it in a call, or use the bell. The sentences are understood in English, Greek, Spanish, French, German, Italian and Portuguese. Reminders ring only while Fluffin runs; *Stay by the clock* keeps it running when you close the window.

**Explain or rewrite:** mark text in any program and press `Ctrl + Shift + E`. Pombo explains, fixes, shortens, softens or translates it, and *Replace it* puts the new text in place of the old. Fluffin copies the marked text to read it, then puts your clipboard back. It cannot reach programs that run as administrator.

**Using your PC:** turn on *Settings > Pombo > Let Pombo use your PC*. Plain requests ("open Google", "new tab", "go back", "scroll down", "search for lofi on YouTube", "open Notepad") are then done at once in any chat, without the model. For everything else just ask, in a chat, in his small window or in a call. When a message needs the PC, any model that can use tools sees the window in front (its buttons, fields and text), clicks, types, presses keys and opens things, and asks first, in Pombo's bar. Stop him with Esc, F9 or the Stop button, by opening Fluffin, or by using your own mouse or keyboard while he acts. While he works, Fluffin watches for your input only to stop him; nothing of it is kept. Command windows ask every time. Models under about 3.5 billion parameters ask more often, and he gives up when he repeats himself.

**In a call** he asks aloud and you answer "yes" or "no"; "stop" ends what he is doing. The call goes on in his bar while Fluffin is out of the way.

**Files and code:** ask for a file, a game or a program and he makes it in `Fluffin\Projects` in your user folder (or in the workspace's folder), compiles or runs it, reads the errors and corrects them. He uses only the compilers and languages that are on the PC, never a shell, and installs nothing by himself. The C# compiler that is part of Windows is always there, and web pages need none. He asks once for each task; commands that download packages or run loose code ask every time. A program he runs has the same rights as you. Every changed file can be put back.

**Custom instructions:** *Settings > Models*. Every model reads them first, in every chat and call.

**Exactly what you say:** *Settings > Models > Do exactly what I say* tells every model to follow your words to the letter. It cannot remove what a model's makers trained it to refuse.

**What he remembers:** your name, what you like and whatever you ask him to remember. Each fact is listed under *Settings > Pombo*, where you can delete one, delete all or turn it off. It is kept only on this computer.

His colour, hat, tricks and the mood of his voice are under *Settings > Pombo*.

## Documents

Drop a PDF, a Word file (`.docx`) or a text file on a chat, or use the paper clip. The text is read on this computer and saved with the conversation. A short document is given to the model whole. From a long one, the model gets the passages that fit your question best, and the reply says how many of them it read, so a question about the whole of a long document can miss parts. Scanned pages and photos of text are read with the text recognition built into Windows, on this computer; it knows the languages installed in Windows, and hard-to-read scans can have mistakes.

You can also import a GGUF file you already have under *Models > Installed*. It stays where it is.

## Extensions

Extensions give a model tools, under *Settings > Extensions*. They speak the Model Context Protocol (MCP), an open standard many apps use.

| Extension | What it does | Internet |
| --- | --- | --- |
| Files | Finds, reads and writes files in one folder you choose | No |
| Browser | Opens, reads and uses web pages in a separate Edge window | Yes |
| Memory | Remembers facts between conversations, in a file on this computer | No |
| Code documentation | Looks up programming libraries on context7.com | Yes |
| Chrome | Opens and switches tabs in a separate Chrome window, reads, clicks and fills in | Yes |
| Time and dates | Time zones and counting days | No |
| Step by step | Lets a model write down and correct its plan | No |

- **You are asked before a tool is used**, and see exactly what it gets. For tools that only read, by the extension's own word, you can allow the rest of the conversation.
- The ready-made ones come from the npm registry in fixed versions with checksums for every part, and install scripts are not run. They need Node.js; if yours is missing or older than version 20, Fluffin downloads its own copy from nodejs.org.
- **Add your own** takes the configuration block from an extension's page. Fluffin shows the exact program first. It does not check such programs, and they run with your rights: only add what you trust. Keys in the configuration are encrypted for your Windows account.
- Extensions that run on a web server, with a sign-in, are not supported.
- Every tool takes room in the conversation and makes the first reply slower. Switch off what you do not need, next to the message box. Small models use tools less reliably.

### Skills and extensions from GitHub

Paste the address of a GitHub project and Fluffin looks inside. It reads text files only and runs nothing.

- **Skills** (`SKILL.md`) are instructions that teach a model a way of working. You see the full text and how much room it takes before you add it.
- **Extensions** with an MCP configuration in their README can be set up from there, after you confirm the exact program.
- Tools made for a terminal or for one other app, such as RTK, cannot work here. Fluffin says so when it finds nothing it can use.

## Web search

Off until you press the globe in a chat and agree. Then Fluffin sends your question to DuckDuckGo and Wikipedia, gives the model what they return, and lists the sources under the reply. No account or key is needed. DuckDuckGo sometimes refuses automatic searches; Fluffin then uses Wikipedia alone. Small models can still misread a source, so open it when it matters.

## Backup and updates

*Settings > Application > Save a backup* writes chats, workspaces, reminders, skills, settings and what Pombo remembers into one file. It has no password. *Bring a backup back* adds to what is there and deletes nothing. Models and things made in *Create* are not in it.

The installers are kept in a private GitHub project, so Fluffin cannot see new versions there. To update, run a newer installer over the old one; chats, models and settings stay.

If that project is made public, turn on *Settings > Application > Look for new versions*: Fluffin then looks once a day on its GitHub page and tells you. Nothing is downloaded or installed until you press *Update*; the file is checked against its SHA-256 before it runs.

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
- Fluffin only connects to Hugging Face, Ollama and GitHub, for the catalogue, downloads, skills and update checks, to DuckDuckGo and Wikipedia if you turn on web search, to Microsoft if the Visual C++ runtime is missing, and to nodejs.org and the npm registry when you add an extension. *Settings > Privacy* lists each host, and **Local-only mode** blocks them all.
- Adding an OpenAI-compatible server that is not on this computer sends the messages of chats that use it to that server. The app warns you.
- Extensions are other people's programs. Those that use the internet can send what a model gives them; you see that before you allow it. In Local-only mode they stay off.

More under *Settings > Privacy*: hide the window from screenshots and screen sharing, blur it when you switch away, delete old conversations by age, forget everything on exit, keep descriptions out of picture files, send traffic through a proxy such as Tor, and a list of every host contacted since the app was opened.

## Speed

- *Simple mode* (Settings > Appearance) is on at first. It hides technical words such as context and precision, and the finer chat settings. Turn it off to see everything.
- *Thinking before it answers* (Settings > Models, or per conversation) sets how long a reasoning model thinks first. The default is hardly any, which gives the fastest answers.
- Large files are downloaded over 8 connections. Change it under *Settings > Models*.

## Known limits

- Ollama has no public catalogue API, so its library is read from the public web page. If that page changes, the app reports an error for that source and keeps the saved list.
- Models that need you to accept terms on Hugging Face cannot be downloaded in the app. Download the GGUF file in your browser and import it.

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
| `cargo test -p muse-core --test live -- --ignored` | Real engines and real registries. See [Testing](docs/ARCHITECTURE.md#testing) |
| `npm run test:e2e` | Drives the built app on Linux. See [Testing](docs/ARCHITECTURE.md#testing) |
| `npm run tauri build` | Builds the installer |
| `python scripts/icons.py` | Redraws the icon and installer pictures |

The design is described in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Licence

Copyright (c) 2026 Fluffin. All rights reserved. The source may not be copied, changed or redistributed without written permission; see [LICENSE](LICENSE). Components by others keep their own licences, listed in [THIRD-PARTY.md](THIRD-PARTY.md).
