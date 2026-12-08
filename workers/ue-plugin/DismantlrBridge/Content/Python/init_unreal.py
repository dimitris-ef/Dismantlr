"""Dismantlr Bridge: a tiny local HTTP server inside the Unreal Editor.

The Dismantlr app polls GET /status to show "Connected", and after sending models it calls
POST /reveal so the Content Browser jumps to them, or POST /place to put them in the open level.
It only listens on 127.0.0.1.

Unreal's Python API must be used from the game thread, so requests are queued and run from
a Slate tick callback; the HTTP thread waits for the result.
"""

import json
import math
import os
import queue
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import unreal

PORTS = range(30333, 30343)
VERSION = 3

_tasks = queue.Queue()


def _run_on_game_thread(fn, timeout=20.0):
    done = threading.Event()
    box = {}

    def task():
        try:
            box["value"] = fn()
        except Exception as e:  # reported back to the app as a 500
            box["error"] = str(e)
        done.set()

    _tasks.put(task)
    if not done.wait(timeout):
        raise TimeoutError("The editor is busy")
    if "error" in box:
        raise RuntimeError(box["error"])
    return box.get("value")


def _tick(_delta_seconds):
    while not _tasks.empty():
        _tasks.get_nowait()()


def _reveal(packages):
    """Make sure the registry knows the new files, then select them in the Content Browser."""
    registry = unreal.AssetRegistryHelpers.get_asset_registry()
    folders = sorted({p.rsplit("/", 1)[0] for p in packages})
    registry.scan_paths_synchronous(folders, True)
    found = [p for p in packages if unreal.EditorAssetLibrary.does_asset_exist(p)]
    if found:
        unreal.EditorAssetLibrary.sync_browser_to_objects(found)
    return {"revealed": found}


def _ground_z(world, x, y, top, bottom):
    """Height of the first surface below (x, y), or None if there is nothing to stand on."""
    try:
        hit = unreal.SystemLibrary.line_trace_single(
            world, unreal.Vector(x, y, top), unreal.Vector(x, y, bottom),
            unreal.TraceTypeQuery.TRACE_TYPE_QUERY1, True, [], unreal.DrawDebugTrace.NONE, True)
    except Exception:
        return None
    if not hit:
        return None
    fields = hit.to_tuple()
    # (blocking_hit, initial_overlap, time, distance, location, impact_point, ...)
    return fields[5].z if fields[0] else None


def _place(packages, spacing, rotate_deg=0.0):
    """Spawns the meshes in front of the editor camera, side by side on the floor, as one undo step."""
    _reveal(packages)
    editor = unreal.get_editor_subsystem(unreal.UnrealEditorSubsystem)
    actors = unreal.get_editor_subsystem(unreal.EditorActorSubsystem)
    world = editor.get_editor_world()
    cam_loc, cam_rot = editor.get_level_viewport_camera_info()

    forward = cam_rot.get_forward_vector()
    forward = unreal.Vector(forward.x, forward.y, 0.0)
    forward = forward / max(forward.length(), 1e-4)
    right = unreal.Vector(-forward.y, forward.x, 0.0)

    meshes = [m for m in (unreal.load_asset(p) for p in packages) if isinstance(m, unreal.StaticMesh)]
    if not meshes:
        return {"placed": []}
    boxes = [m.get_bounding_box() for m in meshes]
    widths = [max(b.max.x - b.min.x, b.max.y - b.min.y) for b in boxes]
    columns = len(meshes) if len(meshes) <= 6 else int(math.ceil(math.sqrt(len(meshes))))
    row_width = max(sum(widths[i:i + columns]) + spacing * (min(columns, len(meshes) - i) - 1)
                    for i in range(0, len(meshes), columns))
    depth = max(widths)
    distance = max(300.0, row_width * 0.9 + depth)
    # Many packs model the front on -X, so by default -X faces the camera; rotate_deg corrects other packs.
    yaw = cam_rot.yaw + rotate_deg

    placed = []
    with unreal.ScopedEditorTransaction("Dismantlr: place models"):
        for row_start in range(0, len(meshes), columns):
            row = list(range(row_start, min(row_start + columns, len(meshes))))
            width = sum(widths[i] for i in row) + spacing * (len(row) - 1)
            along = -width / 2
            ahead = distance + (row_start // columns) * (depth + spacing)
            for i in row:
                centre = cam_loc + forward * ahead + right * (along + widths[i] / 2)
                along += widths[i] + spacing
                floor = _ground_z(world, centre.x, centre.y, cam_loc.z + 500, cam_loc.z - 10000)
                if floor is None:
                    floor = cam_loc.z - 170  # roughly where a standing camera's floor would be
                location = unreal.Vector(centre.x, centre.y, floor - boxes[i].min.z)
                actor = actors.spawn_actor_from_object(meshes[i], location, unreal.Rotator(0, 0, yaw))
                if actor:
                    placed.append(actor)
    actors.set_selected_level_actors(placed)
    return {"placed": [a.get_actor_label() for a in placed], "level": world.get_name()}


STATUS = {
    "app": "dismantlr-bridge",
    "version": VERSION,
    # Lets Dismantlr tell which editor window a model was dropped on.
    "pid": os.getpid(),
    "project": unreal.Paths.convert_relative_path_to_full(unreal.Paths.get_project_file_path()),
    "engine": unreal.SystemLibrary.get_engine_version().split("-")[0],
}


class _Handler(BaseHTTPRequestHandler):
    def _reply(self, code, data):
        body = json.dumps(data).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if self.path == "/status":
            self._reply(200, STATUS)
        else:
            self._reply(404, {"error": "not found"})

    def do_POST(self):
        try:
            length = int(self.headers.get("Content-Length", 0))
            body = json.loads(self.rfile.read(length) or b"{}")
            if self.path == "/reveal":
                self._reply(200, _run_on_game_thread(lambda: _reveal(body.get("packages", []))))
            elif self.path == "/place":
                packages, spacing = body.get("packages", []), float(body.get("spacing_cm", 50))
                rotate = float(body.get("rotate_deg", 0))
                self._reply(200, _run_on_game_thread(lambda: _place(packages, spacing, rotate)))
            else:
                self._reply(404, {"error": "not found"})
        except Exception as e:
            self._reply(500, {"error": str(e)})

    def log_message(self, *_args):
        pass


def _start():
    # Headless runs (commandlets, like Dismantlr's own workers) never tick Slate; stay out of them.
    if "-run=" in unreal.SystemLibrary.get_command_line().lower():
        return
    for port in PORTS:
        try:
            server = ThreadingHTTPServer(("127.0.0.1", port), _Handler)
        except OSError:
            continue  # another editor already has this port
        threading.Thread(target=server.serve_forever, name="DismantlrBridge", daemon=True).start()
        tick = unreal.register_slate_post_tick_callback(_tick)

        def _stop():
            unreal.unregister_slate_post_tick_callback(tick)
            server.shutdown()

        if hasattr(unreal, "register_python_shutdown_callback"):
            unreal.register_python_shutdown_callback(_stop)
        unreal.log("Dismantlr Bridge listening on 127.0.0.1:{}".format(port))
        return
    unreal.log_warning("Dismantlr Bridge: no free port in {}-{}".format(PORTS.start, PORTS.stop - 1))


_start()
