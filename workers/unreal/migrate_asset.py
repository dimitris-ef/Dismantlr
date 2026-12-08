"""Send assets, and only the files they need, from the vault project into a target project.

Args (DISMANTLR_ARGS): {"assets": ["/Game/LoftOffice/Meshes/SM_Chair_2", ...],
                        "target_content_dir": "C:/.../MyProject/Content", "out": "C:/.../migrate.json"}
"""

import os
import sys
import time

import unreal

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dismantlr_common as dc  # noqa: E402


def target_file(target_content_dir, package_name):
    return os.path.join(target_content_dir, package_name[len("/Game/"):])


def in_target(target_content_dir, package_name):
    base = target_file(target_content_dir, package_name)
    return any(os.path.exists(base + ext) for ext in (".uasset", ".umap"))


def main():
    args = dc.read_args()
    assets = args.get("assets") or [args["asset"]]
    target = os.path.normpath(args["target_content_dir"])

    packages = sorted({p for asset in assets for p in dc.dependency_closure(asset)})
    already_there = [p for p in packages if in_target(target, p)]

    options = unreal.MigrationOptions()
    options.set_editor_property("prompt", False)
    options.set_editor_property("ignore_dependencies", False)
    options.set_editor_property("asset_conflict", unreal.AssetMigrationConflict.SKIP)

    started = time.time()
    unreal.AssetToolsHelpers.get_asset_tools().migrate_packages(assets, target, options)
    seconds = round(time.time() - started, 1)

    dc.write_result(args["out"], {
        "assets": assets,
        "target_content_dir": target,
        "seconds": seconds,
        "packages": packages,
        "already_in_target": already_there,
        "copied": [p for p in packages if p not in already_there and in_target(target, p)],
        "missing_after_migrate": [p for p in packages if not in_target(target, p)],
        "estimated_mb": round(dc.closure_size_bytes(packages) / 1e6, 2),
    })


main()
