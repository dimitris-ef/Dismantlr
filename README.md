<p align="center"><img src="app/app-icon.svg" width="128" height="128" alt="Dismantlr logo"></p>

# Dismantlr

<p align="center">
  <a href="https://github.com/dimitris-ef/Dismantlr/releases/latest"><img src="https://img.shields.io/github/v/release/dimitris-ef/Dismantlr" alt="Latest release" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-PolyForm%20Noncommercial%201.0.0-blue" alt="License: PolyForm Noncommercial 1.0.0" /></a>
</p>

Dismantlr is **source-available**: free for personal and noncommercial use. Commercial use needs permission (see [License & commercial use](#license--commercial-use)).

A desktop library for the 3D models in Unreal Engine 5 asset packs you own. Dismantlr takes each pack
apart into single models, renders a thumbnail and a spinning preview of each one, tags them, and sends any
model to your UE5 project in about a second: just that model and the files it needs, nothing else from the pack.

It also includes an **MCP server**, so Claude (or any MCP client) can search your library, look at models and
place them in the level you have open in Unreal, straight from chat.

Windows only for now.

## Features

- **Add packs** from your Unreal projects. Dismantlr copies them into a "vault" project, so your own projects stay untouched
- **Browse and filter** by name, category, pack, environment, size and triangle count
- **Previews:** Unreal-rendered thumbnails, hover-to-spin turntables, and a 3D view on demand
- **Send to Unreal:** copy one model or many into your project, or drag cards onto an open Unreal Editor
- **Place in level** in front of the editor camera (with the Dismantlr Bridge plugin)
- **Categories and AI tags:** automatic categories, plus optional AI tagging with your own Claude API key
- **MCP server:** `search_models`, `show_model`, `send_to_unreal`, `place_in_level` and more ([docs/mcp.md](docs/mcp.md))

## Requirements

- Windows 10 or 11
- Unreal Engine 5, installed through the Epic Games Launcher
- Two Unreal projects:
  - a **vault**, an empty project on the same engine version as your Unreal install. Dismantlr keeps the packs it has taken apart here
  - a **target**, the project you send models to (the same engine version as the vault, or newer)

## Install

Download `Dismantlr-Setup-<version>.exe` from the [latest release](https://github.com/dimitris-ef/Dismantlr/releases/latest) and run it.
The installer isn't code-signed, so SmartScreen may say "Windows protected your PC". Click **More info → Run anyway**.
It installs:

- `dismantlr.exe`, the app
- `dismantlr-mcp.exe`, the MCP server
- `workers\`, the Python scripts Dismantlr runs inside Unreal, and the Dismantlr Bridge editor plugin

## First run

1. Open **Settings** (gear button). Dismantlr picks the newest Unreal install it finds and lists the
   `.uproject` files in your Documents folder.
2. Choose your **vault** and **target** projects, and save.
3. Optional: click **Install** next to the Bridge plugin to add it to the target project. This lets Dismantlr
   select sent models in the Content Browser, accept drag and drop, and place models in the level.
4. Click **Add packs** in the sidebar and choose packs from your Unreal projects. Big packs can take a while,
   because every model is rendered in Unreal.

Your library is stored in `Documents\Dismantlr\library` unless you change it in Settings.

## Use it from Claude (MCP)

In Command Prompt, register the installed server with Claude Code:

```bat
claude mcp add --scope user dismantlr -- "%LOCALAPPDATA%\Dismantlr\dismantlr-mcp.exe"
```

(If you used the `.msi` installer, the exe is in `C:\Program Files\Dismantlr` instead.) See [docs/mcp.md](docs/mcp.md) for all the tools.

## AI tagging (optional)

Settings → AI tagging uses the Claude API with **your own** API key. The key is stored in Windows Credential
Manager, never in a file, and is sent only to the Claude API. Tagging costs roughly a cent per model. You can
also tag for free from a Claude chat through the MCP server.

## Build from source

You need [Node.js](https://nodejs.org) 20+ and [Rust](https://rustup.rs) (stable, MSVC).

```bash
cd app
npm install
npm run tauri dev     # run from source
npm run release       # build the exes and installers into src-tauri/target/dist/release/bundle
```

## Project layout

- `app/`: the desktop app (Tauri 2, Rust, React, TypeScript, three.js). See [app/README.md](app/README.md)
- `app/src-tauri/src/bin/dismantlr-mcp.rs`: the MCP server
- `workers/unreal/`: Python scripts that run in headless Unreal (scan, render previews, export, migrate)
- `workers/ue-plugin/`: the Dismantlr Bridge editor plugin (Python only, no C++ build needed)

## Notes

- Dismantlr only works with packs you already have in your own Unreal projects. It doesn't download or
  share any assets, and the models stay under their original licences.
- Everything runs on your computer. Nothing is sent anywhere except AI tagging requests, if you turn that on.

## License & commercial use

Dismantlr is released under the [PolyForm Noncommercial License 1.0.0](LICENSE). It is source-available, not "open source" in the OSI sense, because commercial use is not included.

- **Free** for personal, hobby, educational and non-profit use. You may use it, change it and share it for those purposes.
- **Commercial use needs written permission from the author.** That includes use by businesses, in paid websites or services, and bundling it in paid products. To ask, open a GitHub issue or contact [`dimitris-ef`](https://github.com/dimitris-ef).
- **Keep the notice.** Every copy, changed or not, must include the license terms (or their URL) and the `Required Notice:` copyright line at the top of [LICENSE](LICENSE).

Dismantlr is not affiliated with Epic Games. Unreal and Unreal Engine are trademarks of Epic Games, Inc.
