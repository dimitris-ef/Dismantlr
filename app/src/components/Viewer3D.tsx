import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import { fileUrl } from "../api";
import { formatCount } from "../filtering";
import type { Model } from "../types";

interface Props {
  model: Model;
  onClose: () => void;
}

/** Free-orbit preview of the glTF copy (materials baked by Unreal, so close to but not exactly the original). */
export function Viewer3D({ model, onClose }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const [wireframe, setWireframe] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const materials = useRef<THREE.Material[]>([]);

  useEffect(() => {
    const el = host.current;
    if (!el || !model.glb) return;

    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setPixelRatio(window.devicePixelRatio);
    renderer.setSize(el.clientWidth, el.clientHeight);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    el.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x1b1e22);
    const pmrem = new THREE.PMREMGenerator(renderer);
    scene.environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;

    const camera = new THREE.PerspectiveCamera(35, el.clientWidth / el.clientHeight, 0.01, 1000);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;

    let frame = 0;
    const loop = () => {
      frame = requestAnimationFrame(loop);
      controls.update();
      renderer.render(scene, camera);
    };

    new GLTFLoader().load(
      fileUrl(model.glb),
      (gltf) => {
        const root = gltf.scene;
        scene.add(root);
        root.traverse((o) => {
          if (o instanceof THREE.Mesh) materials.current.push(...[o.material].flat());
        });
        const box = new THREE.Box3().setFromObject(root);
        const size = box.getSize(new THREE.Vector3());
        const center = box.getCenter(new THREE.Vector3());
        const radius = size.length() / 2 || 1;
        const grid = new THREE.GridHelper(radius * 6, 12, 0x3a4048, 0x2a2f35);
        grid.position.y = box.min.y;
        scene.add(grid);
        controls.target.copy(center);
        camera.position.copy(center).add(new THREE.Vector3(1, 0.6, 1).normalize().multiplyScalar(radius * 3.2));
        camera.near = radius / 100;
        camera.far = radius * 100;
        camera.updateProjectionMatrix();
        loop();
      },
      undefined,
      (e) => setError(String(e)),
    );

    const onResize = () => {
      camera.aspect = el.clientWidth / el.clientHeight;
      camera.updateProjectionMatrix();
      renderer.setSize(el.clientWidth, el.clientHeight);
    };
    window.addEventListener("resize", onResize);

    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("resize", onResize);
      controls.dispose();
      pmrem.dispose();
      renderer.dispose();
      el.removeChild(renderer.domElement);
      materials.current = [];
    };
  }, [model.glb]);

  useEffect(() => {
    materials.current.forEach((m) => {
      if ("wireframe" in m) (m as THREE.MeshStandardMaterial).wireframe = wireframe;
    });
  }, [wireframe]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div className="viewer-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="viewer">
        <div className="viewer-bar">
          <strong>{model.displayName}</strong>
          <span className="muted">{formatCount(model.triangles)} tris · glTF preview, materials baked by Unreal</span>
          <label className="toggle">
            <input type="checkbox" checked={wireframe} onChange={(e) => setWireframe(e.target.checked)} />
            Wireframe
          </label>
          <button className="btn-ghost" onClick={onClose}>
            Close
          </button>
        </div>
        <div className="viewer-canvas" ref={host}>
          {error && <p className="viewer-error">Could not load the 3D file: {error}</p>}
        </div>
      </div>
    </div>
  );
}
