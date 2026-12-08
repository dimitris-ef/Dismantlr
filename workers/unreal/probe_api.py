"""Print which Unreal Python APIs Dismantlr needs are available in this engine.

Run headless:
    UnrealEditor-Cmd.exe <project>.uproject -run=pythonscript -script="probe_api.py"
"""

import unreal


def find(names, pattern):
    return sorted(n for n in names if pattern.lower() in n.lower())


all_names = dir(unreal)

unreal.log("DISMANTLR engine: " + unreal.SystemLibrary.get_engine_version())

for pattern in ("gltf", "thumbnail", "migrat", "LevelEditorSubsystem", "EditorActorSubsystem",
                "EditorLoadingAndSavingUtils", "AssetRegistryDependencyOptions"):
    unreal.log("DISMANTLR {}: {}".format(pattern, find(all_names, pattern)))

tools = unreal.AssetToolsHelpers.get_asset_tools()
unreal.log("DISMANTLR AssetTools methods: {}".format(find(dir(tools), "migrat")))

for cls_name in ("MigrationOptions", "GLTFExportOptions", "GLTFExporter", "RenderingLibrary",
                 "SceneCaptureComponent2D", "EditorLoadingAndSavingUtils"):
    cls = getattr(unreal, cls_name, None)
    if cls is None:
        unreal.log("DISMANTLR {}: missing".format(cls_name))
        continue
    members = [m for m in dir(cls) if not m.startswith("_")]
    if cls_name in ("MigrationOptions", "GLTFExportOptions"):
        members = [m for m in members if m not in dir(unreal.StructBase) and m not in dir(unreal.Object)]
    elif cls_name == "SceneCaptureComponent2D":
        members = [m for m in members if "capture" in m or "show" in m or "texture" in m]
    unreal.log("DISMANTLR {} members: {}".format(cls_name, members))

unreal.log("DISMANTLR export_to_gltf doc: {}".format(
    " | ".join((unreal.GLTFExporter.export_to_gltf.__doc__ or "").splitlines())))
unreal.log("DISMANTLR export_render_target doc: {}".format(
    " | ".join((unreal.RenderingLibrary.export_render_target.__doc__ or "").splitlines())))
unreal.log("DISMANTLR rhi: {}".format(unreal.SystemLibrary.get_rhi_name()
                                       if hasattr(unreal.SystemLibrary, "get_rhi_name") else "n/a"))

method = getattr(tools, "migrate_packages", None)
if method is not None:
    unreal.log("DISMANTLR migrate_packages doc: {}".format(method.__doc__))
