# Dismantlr MCP server

Lets Claude use your Dismantlr library from chat: find models, look at them, copy them into Unreal
projects and place them in the open level, with no screen control. Source:
[`app/src-tauri/src/bin/dismantlr-mcp.rs`](../app/src-tauri/src/bin/dismantlr-mcp.rs). It reuses the
app's code and reads the same settings (`%APPDATA%\Dismantlr\settings.json`), so it works whether or
not the app is open.

## Setup

The installer puts `dismantlr-mcp.exe` next to `dismantlr.exe` (by default in
`%LOCALAPPDATA%\Dismantlr`). Register it with Claude Code:

```bash
claude mcp add --scope user dismantlr -- "%LOCALAPPDATA%\Dismantlr\dismantlr-mcp.exe"
```

Other MCP clients (Claude Desktop and so on) can use the same exe as a stdio server with no arguments.
From source: `cargo build --release --bin dismantlr-mcp` in `app/src-tauri`.

## Tools

| Tool | What it does |
| --- | --- |
| `search_models` | Words (name, tags, AI description), category, pack, environment, triangles, size |
| `show_model` | Details plus the Unreal-rendered thumbnail and four views a quarter turn apart |
| `list_library` | Packs, environments, prefabs, models per category |
| `list_open_editors` | Unreal Editors open right now (found from running processes, plugin or not), and the default target |
| `send_to_unreal` | Copies models, and only the files they need, into a project; selects them if it is open |
| `place_in_level` | Copies models into an open project and places them on the floor in front of the editor camera, facing it, as one undo step; `rotate_deg` turns them if a pack faces another way (plugin v3) |
| `set_model_tags` | Saves a category, tags and a description per model (AI tagging from chat) |

## Categories and AI tags

Every model has a category guessed from its name and size (`tagging.rs`). AI tagging replaces the guess
and adds search tags and a one-line description, stored in `<library>/ai_tags.json`. It can come from:

- **The app** (Settings → AI tagging): calls the Claude API with your key, which is kept in the
  Windows Credential Manager; Claude Opus 5.5 at low effort, roughly a cent per model.
- **Claude in chat**, through `show_model` and `set_model_tags`, with no API key.
