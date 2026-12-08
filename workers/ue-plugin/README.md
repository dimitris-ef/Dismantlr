# Dismantlr Bridge (Unreal Editor plugin)

A Python-only editor plugin, so it needs no C++ build and works on any UE 5 version with Python. Dismantlr
installs it from Settings by copying `DismantlrBridge/` into `<project>/Plugins/`; no `.uproject` edit is needed.
It loads the next time the editor opens the project (Unreal may show a "New plugins are available" notice).

It runs a small HTTP server on `127.0.0.1`, on the first free port from 30333 to 30342:

| Request | What it does |
| --- | --- |
| `GET /status` | `{app, version, pid, project, engine}`, so Dismantlr can show "Open in Unreal" and match a drop to this editor's window |
| `POST /reveal` `{"packages": [...]}` | Scans the folders of newly copied packages and selects them in the Content Browser |
| `POST /place` `{"packages": [...], "spacing_cm": 50}` | Spawns the meshes in the open level, side by side on the floor in front of the editor camera, as one undo step, and selects them (v3) |

Unreal's Python API is only safe on the game thread, so requests are queued and run from a Slate tick callback.
The server does not start in commandlets (`-run=`), so Dismantlr's headless workers are not affected.

## Drag and drop

Unreal sends dropped files through its import factories, and a Python factory cannot report the asset it
produced (`UAssetImportTask::Result` is not exposed to scripts), so a dropped file would always end in an
"Import failed" dialog. Dismantlr therefore does the drop itself: when a card is released, it finds the
window under the mouse, matches its process id to an editor's `/status`, copies the model's files into
that editor's project and calls `/reveal`. This works for any open project with the plugin, not only the
target in Settings. Version 1 of the plugin did not report `pid`; reinstall it to enable dropping.
