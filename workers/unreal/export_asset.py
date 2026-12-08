"""Export static meshes as previews: a glTF with baked materials and a thumbnail rendered by Unreal.

One Unreal launch handles a whole list, because startup costs far more than each export.

Args (DISMANTLR_ARGS): {"assets": ["/Game/LoftOffice/Meshes/SM_Chair_2", ...],
                        "out_dir": "C:/.../models", "thumbnail_size": 512,
                        "outputs": {"gltf": false, "thumbnail": true, "turntable": true},
                        "turntable_frames": 24, "turntable_size": 320,
                        "preview": {"bake_size": 512, "jpeg_quality": 85, "quantize": true}}
Writes into <out_dir>/<name>/: <name>.glb, thumbnail.png and turn_00.png..turn_23.png; plus <out_dir>/export.json.
"""

import math
import os
import sys
import time

import unreal

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import dismantlr_common as dc  # noqa: E402

# (pitch, yaw, intensity in lux) for key, fill, rim and a soft bounce from below.
# Scene-capture exposure settings had no effect in UE 5.6, so brightness comes from these.
LIGHTS = ((-40, 45, 20.0), (-15, -60, 9.0), (-30, 200, 14.0), (35, -20, 4.0))
FOV = 30.0


# Preview copies only need to look right in a small 3D view. Unreal's defaults (1024 px PNG per baked
# material input, full-precision vertices) made them up to 13x the size of the pack itself.
DEFAULT_PREVIEW = {"bake_size": 512, "jpeg_quality": 85, "quantize": True}


def export_gltf(mesh, path, preview):
    options = unreal.GLTFExportOptions()
    options.set_editor_property("bake_material_inputs", unreal.GLTFMaterialBakeMode.USE_MESH_DATA)
    options.set_editor_property("export_preview_mesh", False)
    size = options.get_editor_property("default_material_bake_size")
    size.set_editor_property("x", preview["bake_size"])
    size.set_editor_property("y", preview["bake_size"])
    size.set_editor_property("auto_detect", False)
    options.set_editor_property("default_material_bake_size", size)
    if preview["jpeg_quality"]:
        # Textures that need alpha are still written as PNG.
        options.set_editor_property("texture_image_format", unreal.GLTFTextureImageFormat.JPEG)
        options.set_editor_property("texture_image_quality", preview["jpeg_quality"])
    options.set_editor_property("use_mesh_quantization", preview["quantize"])
    messages = unreal.GLTFExporter.export_to_gltf(mesh, path, options, set())
    return {
        "ok": os.path.exists(path),
        "warnings": [str(w) for w in (messages.warnings if messages else [])][:10],
        "errors": [str(e) for e in (messages.errors if messages else [])][:10],
    }


def spawn(actor_class, location=None, rotation=None):
    subsystem = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    return subsystem.spawn_actor_from_class(actor_class, location or unreal.Vector(),
                                            rotation or unreal.Rotator())


class ThumbnailStage:
    """A blank level with lights, one mesh actor and a scene capture, reused for every asset."""

    def __init__(self):
        self.world = unreal.EditorLoadingAndSavingUtils.new_blank_map(False)
        # Key, fill and rim lights. A sky light would need a capture pass that never runs headless.
        for pitch, yaw, intensity in LIGHTS:
            light = spawn(unreal.DirectionalLight, rotation=unreal.Rotator(roll=0, pitch=pitch, yaw=yaw))
            light.light_component.set_intensity(intensity)
        self.actor = spawn(unreal.StaticMeshActor)
        self.capture = spawn(unreal.SceneCapture2D)
        comp = self.capture.capture_component2d
        comp.set_editor_property("fov_angle", FOV)
        comp.set_editor_property("capture_source", unreal.SceneCaptureSource.SCS_FINAL_COLOR_LDR)
        comp.set_editor_property("capture_every_frame", False)
        self.targets = {}
        self.radius = 1.0

    def place(self, mesh):
        """Centers the mesh at the origin and waits until it can be drawn with its real materials."""
        box = mesh.get_bounding_box()
        center = (box.min + box.max) * 0.5
        self.radius = max((box.max - box.min).length() * 0.5, 1.0)
        self.actor.static_mesh_component.set_static_mesh(mesh)
        self.actor.set_actor_location(unreal.Vector(-center.x, -center.y, -center.z), False, False)
        # Compile the mesh's material shaders and stream its textures fully, or the capture
        # shows Unreal's grey checker placeholder material.
        unreal.AutomationLibrary.finish_loading_before_screenshot()

    def shoot(self, yaw_degrees, size, out_dir, filename):
        if size not in self.targets:
            self.targets[size] = unreal.RenderingLibrary.create_render_target2d(
                self.world, size, size, unreal.TextureRenderTargetFormat.RTF_RGBA8)
        target = self.targets[size]
        distance = self.radius / math.sin(math.radians(FOV / 2)) * 1.05
        pitch, yaw = math.radians(25), math.radians(yaw_degrees)
        eye = unreal.Vector(math.cos(pitch) * math.cos(yaw), math.cos(pitch) * math.sin(yaw),
                            math.sin(pitch)) * distance
        self.capture.set_actor_location_and_rotation(
            eye, unreal.MathLibrary.find_look_at_rotation(eye, unreal.Vector()), False, False)
        comp = self.capture.capture_component2d
        comp.set_editor_property("texture_target", target)
        comp.capture_scene()
        unreal.RenderingLibrary.export_render_target(self.world, target, out_dir, filename)
        return os.path.exists(os.path.join(out_dir, filename))


# The thumbnail's camera angle; turntable frame 0 starts here and steps around the model.
THUMBNAIL_YAW = -135.0


def main():
    args = dc.read_args()
    assets = args.get("assets") or [args["asset"]]
    out_root = args["out_dir"]
    preview = {**DEFAULT_PREVIEW, **args.get("preview", {})}
    outputs = {"gltf": False, "thumbnail": True, "turntable": True, **args.get("outputs", {})}
    frames = args.get("turntable_frames", 24)
    stage = ThumbnailStage() if outputs["thumbnail"] or outputs["turntable"] else None
    started = time.time()

    results = []
    for i, asset in enumerate(assets, 1):
        name = asset.rsplit("/", 1)[-1]
        out_dir = os.path.join(out_root, name)
        os.makedirs(out_dir, exist_ok=True)
        mesh = unreal.load_asset(asset)
        if not isinstance(mesh, unreal.StaticMesh):
            results.append({"asset": asset, "error": "not a static mesh"})
            continue
        t0 = time.time()
        result = {"asset": asset}
        if outputs["gltf"]:
            result["gltf"] = export_gltf(mesh, os.path.join(out_dir, name + ".glb"), preview)
        if stage:
            stage.place(mesh)
        if outputs["thumbnail"]:
            result["thumbnail"] = stage.shoot(THUMBNAIL_YAW, args.get("thumbnail_size", 512), out_dir, "thumbnail.png")
        if outputs["turntable"]:
            # Separate frames; the app packs them into one turntable.jpg strip.
            result["turntable_frames"] = sum(
                stage.shoot(THUMBNAIL_YAW + f * 360.0 / frames, args.get("turntable_size", 320), out_dir,
                            "turn_{:02d}.png".format(f))
                for f in range(frames))
        result["seconds"] = round(time.time() - t0, 2)
        results.append(result)
        unreal.log("DISMANTLR exported {}/{}: {}".format(i, len(assets), name))

    dc.write_result(os.path.join(out_root, "export.json"), {
        "seconds": round(time.time() - started, 1),
        "assets": results,
    })


if __name__ == "__main__" or "DISMANTLR_ARGS" in os.environ:
    main()
