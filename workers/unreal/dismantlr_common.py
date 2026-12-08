"""Shared helpers for Dismantlr's headless Unreal scripts.

Scripts read their arguments as JSON from the DISMANTLR_ARGS environment variable
and write one JSON result file, so the app never has to parse Unreal's log.
"""

import json
import os

import unreal

HARD_AND_SOFT = unreal.AssetRegistryDependencyOptions(
    include_soft_package_references=True,
    include_hard_package_references=True,
    include_searchable_names=False,
    include_soft_management_references=False,
    include_hard_management_references=False,
)


def read_args():
    return json.loads(os.environ["DISMANTLR_ARGS"])


def write_result(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        json.dump(data, f, indent=2)
    unreal.log("DISMANTLR result written: " + path)


def registry():
    return unreal.AssetRegistryHelpers.get_asset_registry()


def class_name(asset_data):
    return str(asset_data.asset_class_path.asset_name)


def package_files(package_name):
    """Files on disk that make up a /Game package (.uasset or .umap plus .uexp/.ubulk)."""
    if not package_name.startswith("/Game/"):
        return []
    base = os.path.join(unreal.Paths.project_content_dir(), package_name[len("/Game/"):])
    base = os.path.normpath(unreal.Paths.convert_relative_path_to_full(base))
    return [base + ext for ext in (".uasset", ".umap", ".uexp", ".ubulk")
            if os.path.exists(base + ext)]


def dependency_closure(package_name):
    """Every /Game package this package needs, itself included, following hard and soft refs."""
    seen = set()
    stack = [package_name]
    while stack:
        name = stack.pop()
        if name in seen or not name.startswith("/Game/"):
            continue
        seen.add(name)
        for dep in registry().get_dependencies(name, HARD_AND_SOFT) or []:
            stack.append(str(dep))
    return sorted(seen)


def closure_size_bytes(packages):
    return sum(os.path.getsize(f) for p in packages for f in package_files(p))
