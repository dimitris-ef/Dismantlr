# Unreal workers

Python scripts that Dismantlr runs inside Unreal Engine with no editor window. Each script reads its
arguments as JSON from the `DISMANTLR_ARGS` environment variable and writes one JSON result file.

| Script | What it does |
| --- | --- |
| `scan_pack.py` | Lists every model in a pack, scans its maps for usage counts, blueprints and unused meshes |
| `export_asset.py` | Renders thumbnails and 24-frame turntables, and optionally exports `.glb` copies, for a list of meshes |
| `preview_server.py` | Stays running in the background and exports one `.glb` per request, for "3D view" on demand |
| `migrate_asset.py` | Migrates one asset and only its dependencies into a target project |
| `probe_api.py` | Prints which needed APIs exist in an engine version (use when adding a new UE version) |
| `dismantlr_common.py` | Shared helpers: args, results, dependency closure |

## Running

```powershell
$env:DISMANTLR_ARGS = '{"pack_path": "/Game/LoftOffice", "out": "C:/temp/scan.json"}'
& "C:\Program Files\Epic Games\UE_5.6\Engine\Binaries\Win64\UnrealEditor-Cmd.exe" `
  "C:\path\Vault\Vault.uproject" -run=pythonscript -script="C:/path/workers/unreal/scan_pack.py" `
  -unattended -nosplash -nop4 -stdout
```

- `export_asset.py` also needs `-AllowCommandletRendering`, or there is no GPU to render with.
- Add `-FullStdOutLogOutput` to see `unreal.log` lines on stdout.
- The project needs the `PythonScriptPlugin`, `EditorScriptingUtilities` and `GLTFExporter` plugins enabled.
