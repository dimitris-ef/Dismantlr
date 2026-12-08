# Dismantlr app

The desktop app: Tauri 2 (Rust) with a React + TypeScript UI and three.js for the 3D view.

## Run

```bash
npm install
npm run tauri dev     # run from source
npm run release       # build dismantlr.exe, the MCP server and the installers (Windows)
```

`npm run release` puts the installers in `src-tauri/target/dist/release/bundle/`. They install the app, the
MCP server (`dismantlr-mcp.exe`) and the Unreal scripts side by side. The script also strips the build
machine's folder paths from the exes.

## How it finds data

Settings (gear button, or click the Target in the top bar) are saved to `%APPDATA%\Dismantlr\settings.json`.
The dialog lists Unreal versions installed through the Epic Launcher and `.uproject` files under Documents, and
blocks saving when the engine, vault and target versions don't fit together. Before the first save, the library is
`Documents\Dismantlr\library` and Unreal is the newest install found (see [settings.rs](src-tauri/src/settings.rs)):

- **Library:** `library/packs/<Pack>/scan.json` plus `models/<Name>/{thumbnail.png, turntable.jpg}`,
  produced by the Unreal workers in [`../workers/unreal`](../workers/unreal/README.md)
- **Previews:** hovering a card spins the model through `turntable.jpg` (24 Unreal-rendered frames,
  about 0.2 MB). "3D view" makes `<Name>.glb` on first use through a background Unreal
  (`preview_server.py`, about 1.5 s once running), shrinks its textures to 512 px, and keeps opened copies
  up to a size limit (Settings → Previews), removing the least recently opened first
- **Send to Unreal:** copies exactly the files a model needs (its `dependencies` in scan.json) from the vault
  into the target project, which takes about a second; older scans without that list fall back to Unreal's Migrate
- **Open in Unreal:** if the target project is open with the [Dismantlr Bridge](../workers/ue-plugin/README.md)
  plugin (Settings → Install), the top bar shows it and sent models get selected in the Content Browser
- **Drag and drop:** drag cards out of the grid and release them over any Unreal Editor window running the plugin
- **Your tags:** saved in `library/user_tags.json`
- **Add packs** (sidebar): lists pack folders in your Unreal projects, copies the chosen ones into the vault,
  scans them and renders previews, one pack at a time, with progress in the status bar

## Layout

- `src-tauri/src/library.rs`: reads packs, builds automatic tags, saves your tags
- `src-tauri/src/unreal.rs`: runs the Python workers in headless Unreal
- `src/components/`: top bar, sidebar, filter bar, grid, detail panel, 3D viewer, status bar
