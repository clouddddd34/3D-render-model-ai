import { useEffect, useRef } from 'react';
import * as T from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { addLighting, disposeModel, studioColors } from './scene';

export type Shading = 'Material' | 'Clay';
export interface MeshStats { vertices: number; triangles: number }
interface DisplayOptions { shading: Shading; wireframe: boolean }

function drawAxes(canvas: HTMLCanvasElement, camera: T.Camera) {
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  const inverse = camera.quaternion.clone().invert();
  const axes = [
    { label: 'X', direction: new T.Vector3(1, 0, 0) },
    { label: 'Y', direction: new T.Vector3(0, 1, 0) },
    { label: 'Z', direction: new T.Vector3(0, 0, 1) },
  ].map(axis => ({ ...axis, direction: axis.direction.applyQuaternion(inverse) }));
  axes.sort((a, b) => a.direction.z - b.direction.z);
  const css = getComputedStyle(canvas);
  ctx.setTransform(2, 0, 0, 2, 0, 0);
  ctx.clearRect(0, 0, 64, 64);
  ctx.font = '12px Segoe UI';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  for (const { label, direction } of axes) {
    const x = 32 + direction.x * 17;
    const y = 32 - direction.y * 17;
    ctx.strokeStyle = css.color;
    ctx.fillStyle = css.color;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.moveTo(32, 32);
    ctx.lineTo(x, y);
    ctx.stroke();
    ctx.fillText(label, 32 + direction.x * 25, 32 - direction.y * 25);
  }
}

export function Viewport({ model, shading, wireframe, frameRequest, onStats, onError }: {
  model: ArrayBuffer | null;
  shading: Shading;
  wireframe: boolean;
  frameRequest: number;
  onStats: (stats: MeshStats | null) => void;
  onError: (message: string) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const axes = useRef<HTMLCanvasElement>(null);
  const actions = useRef<{ style: (options: DisplayOptions) => void; frame: () => void } | null>(null);
  const display = useRef<DisplayOptions>({ shading, wireframe });
  display.current = { shading, wireframe };

  useEffect(() => {
    const element = host.current!;
    const gizmo = axes.current!;
    let renderer: T.WebGLRenderer;
    try {
      renderer = new T.WebGLRenderer({ antialias: true });
    } catch {
      onError('The viewport could not start. Check that Windows graphics acceleration is available.');
      return;
    }
    const colors = studioColors();
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.setClearColor(colors.viewport);
    renderer.toneMapping = T.ACESFilmicToneMapping;
    element.appendChild(renderer.domElement);

    const scene = new T.Scene();
    const camera = new T.PerspectiveCamera(38, 1, 0.02, 200);
    camera.position.set(2.7, 1.75, 4.8);
    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    addLighting(scene);
    const grid = new T.GridHelper(30, 60, colors.grid, colors.grid);
    scene.add(grid);

    const clay = new T.MeshStandardMaterial({ color: colors.surface, roughness: 0.85 });
    const wire = new T.MeshBasicMaterial({ color: colors.surface, wireframe: true });
    const originals = new Map<T.Mesh, T.Material | T.Material[]>();
    let content: T.Object3D | undefined;
    let bounds: T.Sphere | undefined;
    let disposed = false;
    let needsRender = true;

    function style(options: DisplayOptions) {
      for (const [mesh, original] of originals) {
        mesh.material = options.wireframe ? wire : options.shading === 'Clay' ? clay : original;
      }
      needsRender = true;
    }

    function frame() {
      if (!bounds) return;
      const direction = camera.position.clone().sub(controls.target).normalize();
      const vertical = T.MathUtils.degToRad(camera.fov / 2);
      const horizontal = Math.atan(Math.tan(vertical) * camera.aspect);
      const fit = bounds.radius / Math.sin(Math.min(vertical, horizontal));
      controls.enableDamping = false;
      controls.update();
      controls.target.copy(bounds.center);
      camera.position.copy(bounds.center).addScaledVector(direction, fit * 1.12);
      controls.update();
      controls.enableDamping = true;
    }

    function show(object: T.Object3D) {
      if (disposed) { disposeModel(object); return; }
      const stats = { vertices: 0, triangles: 0 };
      object.traverse(node => {
        if (!(node instanceof T.Mesh)) return;
        const vertices = node.geometry.getAttribute('position')?.count ?? 0;
        stats.vertices += vertices;
        stats.triangles += Math.floor((node.geometry.getIndex()?.count ?? vertices) / 3);
      });
      const box = new T.Box3().setFromObject(object);
      const longest = Math.max(...box.getSize(new T.Vector3()).toArray());
      if (!stats.triangles || !Number.isFinite(longest) || longest <= 0) {
        disposeModel(object);
        onError('This GLB contains no visible mesh. Try generating the model again.');
        return;
      }
      content = object;
      const group = new T.Group();
      object.position.sub(box.getCenter(new T.Vector3()));
      group.add(object);
      group.scale.setScalar(2 / longest);
      scene.add(group);
      const previewBox = new T.Box3().setFromObject(group);
      bounds = previewBox.getBoundingSphere(new T.Sphere());
      controls.minDistance = bounds.radius * 0.25;
      controls.maxDistance = bounds.radius * 35;
      grid.position.y = previewBox.min.y - 0.005;
      object.traverse(node => {
        if (node instanceof T.Mesh) originals.set(node, node.material);
      });
      style(display.current);
      frame();
      onStats(stats);
    }

    if (model) {
      new GLTFLoader().parseAsync(model, '').then(({ scene }) => show(scene)).catch(() => {
        if (!disposed) onError('This GLB could not be opened. Try generating the model again.');
      });
    }

    function resize() {
      const width = element.clientWidth;
      const height = element.clientHeight;
      if (!width || !height) return;
      renderer.setSize(width, height);
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
      needsRender = true;
    }
    const observer = new ResizeObserver(resize);
    observer.observe(element);
    resize();
    const render = () => {
      controls.update();
      if (needsRender) {
        renderer.render(scene, camera);
        needsRender = false;
      }
    };
    controls.addEventListener('change', () => {
      drawAxes(gizmo, camera);
      needsRender = true;
    });
    controls.update();
    drawAxes(gizmo, camera);
    renderer.setAnimationLoop(render);
    actions.current = { style, frame };
    return () => {
      disposed = true;
      actions.current = null;
      observer.disconnect();
      renderer.setAnimationLoop(null);
      controls.dispose();
      if (content) {
        for (const [mesh, original] of originals) mesh.material = original;
        disposeModel(content);
      }
      grid.dispose();
      clay.dispose();
      wire.dispose();
      renderer.dispose();
      renderer.forceContextLoss();
      renderer.domElement.remove();
    };
  }, [model, onStats, onError]);

  useEffect(() => { actions.current?.style({ shading, wireframe }); }, [shading, wireframe]);
  useEffect(() => { actions.current?.frame(); }, [frameRequest]);
  return <>
    <div className="viewport-canvas" ref={host} aria-label="Interactive 3D viewport"/>
    <canvas className="axis-gizmo" ref={axes} width={128} height={128} role="img" aria-label="Viewport axes"/>
  </>;
}
