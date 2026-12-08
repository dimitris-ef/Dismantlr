"""Dismantle an Unreal pack: list every model it contains and how its maps use them.

Args (DISMANTLR_ARGS): {"pack_path": "/Game/LoftOffice", "out": "C:/.../scan.json"}
"""

import os
import sys
import time

import unreal

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dismantlr_common as dc  # noqa: E402


def mesh_stats(mesh):
    stats = {"lods": mesh.get_num_lods(), "materials": len(mesh.get_editor_property("static_materials"))}
    if hasattr(mesh, "get_num_triangles"):
        stats["triangles"] = mesh.get_num_triangles(0)
    box = mesh.get_bounding_box()
    stats["size_cm"] = [round(box.max.x - box.min.x, 1), round(box.max.y - box.min.y, 1),
                        round(box.max.z - box.min.z, 1)]
    try:
        stats["nanite"] = bool(mesh.get_editor_property("nanite_settings").get_editor_property("enabled"))
    except Exception:
        stats["nanite"] = None
    body = mesh.get_editor_property("body_setup")
    if body is None:
        stats["simple_collision_shapes"] = 0
    else:
        geom = body.get_editor_property("agg_geom")
        stats["simple_collision_shapes"] = sum(
            len(geom.get_editor_property(kind))
            for kind in ("box_elems", "sphere_elems", "sphyl_elems", "convex_elems"))
    return stats


def scan_map(package_name, pack_path):
    """Load a map and count every static mesh placement, including instanced ones."""
    world = unreal.EditorLoadingAndSavingUtils.load_map(package_name)
    placements = {}
    blueprints = {}
    for actor in unreal.GameplayStatics.get_all_actors_of_class(world, unreal.Actor):
        actor_class = actor.get_class().get_path_name()
        if actor_class.startswith(pack_path + "/"):
            bp = actor_class.rsplit(".", 1)[0]
            blueprints[bp] = blueprints.get(bp, 0) + 1
        for comp in actor.get_components_by_class(unreal.StaticMeshComponent):
            mesh = comp.get_editor_property("static_mesh")
            if mesh is None:
                continue
            count = comp.get_instance_count() if isinstance(comp, unreal.InstancedStaticMeshComponent) else 1
            path = mesh.get_outermost().get_name()
            placements[path] = placements.get(path, 0) + count
    return placements, blueprints


def main():
    args = dc.read_args()
    pack_path = args["pack_path"].rstrip("/")
    started = time.time()

    reg = dc.registry()
    reg.scan_paths_synchronous([pack_path], True)
    assets = reg.get_assets_by_path(pack_path, recursive=True)

    by_class = {}
    for a in assets:
        by_class.setdefault(dc.class_name(a), []).append(str(a.package_name))

    maps = {}
    usage = {}
    for map_pkg in by_class.get("World", []):
        placements, blueprints = scan_map(map_pkg, pack_path)
        maps[map_pkg] = {"unique_meshes": len(placements), "placements": sum(placements.values()),
                         "blueprints_placed": blueprints}
        for mesh, count in placements.items():
            usage.setdefault(mesh, {})[map_pkg] = count

    blueprint_meshes = {}
    for bp in by_class.get("Blueprint", []):
        meshes = [d for d in dc.dependency_closure(bp)
                  if d in by_class.get("StaticMesh", [])]
        blueprint_meshes[bp] = meshes

    models = []
    for mesh_pkg in by_class.get("StaticMesh", []):
        mesh = unreal.load_asset(mesh_pkg)
        closure = dc.dependency_closure(mesh_pkg)
        maps_used = usage.get(mesh_pkg, {})
        models.append({
            "package": mesh_pkg,
            "name": mesh_pkg.rsplit("/", 1)[-1],
            **mesh_stats(mesh),
            "placements": sum(maps_used.values()),
            "maps": maps_used,
            "in_blueprints": [bp for bp, ms in blueprint_meshes.items() if mesh_pkg in ms],
            "migrate_files": len(closure),
            "migrate_mb": round(dc.closure_size_bytes(closure) / 1e6, 2),
            # Every /Game package the model needs, itself included: Send to Unreal copies exactly these.
            "dependencies": closure,
        })
    models.sort(key=lambda m: -m["placements"])

    dc.write_result(args["out"], {
        "pack_path": pack_path,
        "engine": unreal.SystemLibrary.get_engine_version(),
        "seconds": round(time.time() - started, 1),
        "asset_counts": {k: len(v) for k, v in sorted(by_class.items())},
        "maps": maps,
        "blueprints": blueprint_meshes,
        "models": models,
        "unused_models": [m["package"] for m in models if not m["placements"] and not m["in_blueprints"]],
    })


main()
