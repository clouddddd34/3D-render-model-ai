import { useEffect, useRef } from 'react';
import * as T from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';

export type ViewMode = 'Material' | 'Clay' | 'Wireframe';

export function Viewport({ model, mode, reset, onError }: {
  model: ArrayBuffer | null;
  mode: ViewMode;
  reset: number;
  onError: (message: string) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const stage = useRef<{ applyMode: (value: ViewMode) => void; frame: () => void } | null>(null);
  const modeRef = useRef(mode);
  modeRef.current = mode;

  useEffect(() => {
    const element = host.current!;
    let renderer: T.WebGLRenderer;
    try { renderer = new T.WebGLRenderer({ antialias: true, alpha: true }); }
    catch { onError('The 3D viewport could not start. Check WebGL support.'); return; }
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.setClearColor(0x15171c, 0);
    renderer.toneMapping = T.ACESFilmicToneMapping;
    element.appendChild(renderer.domElement);

    const scene = new T.Scene();
    const camera = new T.PerspectiveCamera(34, 1, 0.02, 80);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.minDistance = 0.8;
    controls.maxDistance = 12;
    controls.maxPolarAngle = Math.PI * 0.9;
    scene.add(new T.HemisphereLight(0xf7f8ea, 0x343a55, 2.3));
    const key = new T.DirectionalLight(0xfff5db, 2.5);
    key.position.set(3, 6, 4);
    const rim = new T.DirectionalLight(0xc9e9ff, 2.8);
    rim.position.set(-4, 3, -5);
    scene.add(key, rim);
    const grid = new T.GridHelper(20, 80, 0x535951, 0x32363f);
    grid.position.y = -1.12;
    scene.add(grid);
    scene.fog = new T.FogExp2(0x17191e, 0.14);

    const clay = new T.MeshStandardMaterial({ color: 0xd6d9bd, roughness: 0.84 });
    const wire = new T.MeshBasicMaterial({ color: 0xcdf480, wireframe: true });
    const objects = new Map<T.Mesh, T.Material | T.Material[]>();
    let content: T.Object3D | undefined;
    let stopped = false;

    function applyMode(value: ViewMode) {
      for (const [mesh, original] of objects) {
        mesh.material = value === 'Clay' ? clay : value === 'Wireframe' ? wire : original;
      }
    }

    const frame = () => {
      camera.position.set(2.8, 1.75, 4.8);
      controls.target.set(0, -0.1, 0);
      controls.update();
    };

    function dispose(object: T.Object3D) {
      object.traverse(node => {
        if (!(node instanceof T.Mesh)) return;
        node.geometry.dispose();
        const original = objects.get(node) ?? node.material;
        for (const material of Array.isArray(original) ? original : [original]) {
          for (const value of Object.values(material)) if (value instanceof T.Texture) value.dispose();
          material.dispose();
        }
      });
    }

    function show(object: T.Object3D) {
      if (stopped) { dispose(object); return; }
      const box = new T.Box3().setFromObject(object);
      const size = box.getSize(new T.Vector3());
      const width = Math.max(size.x, size.y, size.z);
      if (!Number.isFinite(width) || width <= 0) {
        dispose(object);
        onError('The model contains no visible geometry.');
        return;
      }
      content = object;
      const group = new T.Group();
      group.scale.setScalar(2.08 / width);
      object.position.sub(box.getCenter(new T.Vector3()));
      group.add(object);
      group.position.y = -1.10 + size.y * 1.04 / width;
      object.traverse(node => { if (node instanceof T.Mesh) objects.set(node, node.material); });
      scene.add(group);
      applyMode(modeRef.current);
      frame();
    }

    if (model) {
      new GLTFLoader().parseAsync(model, '').then(({ scene }) => show(scene)).catch(() => {
        if (!stopped) onError('The viewport could not open this GLB.');
      });
    } else {
      const geometry = new T.TorusKnotGeometry(0.73, 0.27, 320, 28, 2, 3);
      const material = new T.MeshStandardMaterial({ color: 0xcdf18d, roughness: 0.37, metalness: 0.25 });
      const sample = new T.Mesh(geometry, material);
      const form = new T.Group();
      sample.rotation.set(0.65, 0.25, -0.36);
      form.add(sample);
      show(form);
    }

    const resize = () => {
      const { clientWidth: width, clientHeight: height } = element;
      if (!width || !height) return;
      renderer.setSize(width, height);
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
    };
    const observer = new ResizeObserver(resize);
    observer.observe(element);
    resize();
    frame();
    renderer.setAnimationLoop(() => { controls.update(); renderer.render(scene, camera); });
    stage.current = { applyMode, frame };
    return () => {
      stopped = true;
      stage.current = null;
      observer.disconnect();
      renderer.setAnimationLoop(null);
      controls.dispose();
      if (content) dispose(content);
      grid.dispose();
      clay.dispose();
      wire.dispose();
      renderer.dispose();
      renderer.domElement.remove();
    };
  }, [model, onError]);

  useEffect(() => { stage.current?.applyMode(mode); }, [mode]);
  useEffect(() => { stage.current?.frame(); }, [reset]);
  return <div className="viewport-canvas" ref={host} aria-label="Interactive 3D viewport" />;
}
