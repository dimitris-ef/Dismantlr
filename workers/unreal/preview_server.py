"""Long-running headless worker that makes a model's 3D preview copy when the app asks for one.

Starting Unreal takes 10-20 s, exporting one model about a second, so Dismantlr keeps this running
while it is open. It prints "DISMANTLR preview server port <n>" once it is listening on 127.0.0.1.

Protocol: one JSON line per connection, answered with one JSON line.
    {"asset": "/Game/Pack/Meshes/SM_X", "out": "C:/.../SM_X.glb"} -> {"ok": true}
    {"quit": true}                                                 -> stops the server
It also stops after 10 idle minutes, so a crashed app never leaves it running for long.
"""

import json
import os
import socket
import sys

import unreal

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from export_asset import DEFAULT_PREVIEW, export_gltf  # noqa: E402

IDLE_SECONDS = 600


def handle(request):
    mesh = unreal.load_asset(request["asset"])
    if not isinstance(mesh, unreal.StaticMesh):
        return {"ok": False, "error": "Not a static mesh: " + request["asset"]}
    os.makedirs(os.path.dirname(request["out"]), exist_ok=True)
    result = export_gltf(mesh, request["out"], DEFAULT_PREVIEW)
    unreal.SystemLibrary.collect_garbage()
    return {"ok": result["ok"], "errors": result["errors"]}


def main():
    server = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    server.bind(("127.0.0.1", 0))
    server.listen(4)
    server.settimeout(IDLE_SECONDS)
    unreal.log("DISMANTLR preview server port {}".format(server.getsockname()[1]))
    while True:
        try:
            conn, _ = server.accept()
        except socket.timeout:
            break
        with conn:
            conn.settimeout(30)
            data = b""
            while not data.endswith(b"\n"):
                chunk = conn.recv(65536)
                if not chunk:
                    break
                data += chunk
            try:
                request = json.loads(data or b"{}")
                if request.get("quit"):
                    conn.sendall(b'{"ok": true}\n')
                    break
                reply = handle(request)
            except Exception as e:
                reply = {"ok": False, "error": str(e)}
            conn.sendall((json.dumps(reply) + "\n").encode())
    server.close()


main()
