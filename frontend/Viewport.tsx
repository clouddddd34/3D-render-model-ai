import { useEffect, useRef } from 'react';
import * as T from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { addLighting, disposeModel, studioColors } from './scene';
import { celPass, defaultCel, readCel, type Cel } from './cel';
import type { Hair } from './HairEditor';

export type Shading = 'Material' | 'Clay' | 'Cel';
export type CameraAngle = 'front' | 'rear' | 'positiveX' | 'negativeX';
const directions: Record<CameraAngle, [number, number, number]> = {
  front: [0, 0, 1], rear: [0, 0, -1], positiveX: [1, 0, 0], negativeX: [-1, 0, 0],
};
export interface MeshStats { vertices: number; triangles: number; joints?: number; expressions?: boolean; speech?: boolean; cel?: Cel; hair?: Hair }
export interface Pose { joint: string; degrees: number; skeleton: boolean; weights?: Record<string, number>; speaking?: boolean }
export interface Defects { open: number[][]; multiple: number[][]; winding: number[][]; truncated: boolean }
interface DisplayOptions { shading: Shading; wireframe: boolean; defects?: Defects; pose?: Pose; cel?: Cel }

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

export function Viewport({ model, shading, wireframe, frameRequest, onStats, onError, defects, preserveView, viewRequest, pose, faceRequest, cel, frameHair }: {
  frameHair?: boolean;
  cel?: Cel;
  faceRequest?: number;
  pose?: Pose;
  viewRequest?: { angle: CameraAngle };
  defects?: Defects;
  preserveView?: boolean;
  model: ArrayBuffer | null;
  shading: Shading;
  wireframe: boolean;
  frameRequest: number;
  onStats: (stats: MeshStats | null) => void;
  onError: (message: string) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const axes = useRef<HTMLCanvasElement>(null);
  const orbit = useRef<{position: T.Vector3; target: T.Vector3} | null>(null);
  const actions = useRef<{ style: (options: DisplayOptions) => void; frame: (angle?: CameraAngle) => void; face: () => void } | null>(null);
  const focusFace = useRef(faceRequest);
  focusFace.current = faceRequest;
  const initialAngle = useRef(viewRequest?.angle);
  const display = useRef<DisplayOptions>({ shading, wireframe });
  display.current = { shading, wireframe, defects, pose, cel };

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
    const passes = new Map<T.Mesh, ReturnType<typeof celPass>>();
    let content: T.Object3D | undefined;
    let helper: T.SkeletonHelper | undefined;
    let bounds: T.Sphere | undefined;
    let faceBounds: T.Sphere | undefined;
    let speech: { mesh: T.Mesh; sampler: T.LinearInterpolant; duration: number; mouth: number[] } | undefined;
    let speechStart: number | undefined;
    let disposed = false;
    let needsRender = true;
    let shown: Defects | undefined;
    const markers: (T.LineSegments | T.Points)[] = [];

    function clearMarkers() {
      for (const marker of markers) {
        marker.removeFromParent();
        marker.geometry.dispose();
        (marker.material as T.Material).dispose();
      }
      markers.length = 0;
    }

    function markEdges(data?: Defects) {
      if (!originals.size || data === shown) return;
      shown = data;
      clearMarkers();
      if (!data) return;
      for (const mesh of originals.keys()) {
        const positions = mesh.geometry.getAttribute('position');
        for (const [edges, color] of [[data.open, 0xffc14b], [data.multiple, 0xff4283], [data.winding, 0x42dcff]] as const) {
          if (!edges.length) continue;
          const xyz: number[] = [];
          for (const [a,b] of edges) {
            if (a >= positions.count || b >= positions.count) continue;
            for (const i of [a,b]) xyz.push(positions.getX(i), positions.getY(i), positions.getZ(i));
          }
          const flags = { color, depthTest: false, depthWrite: false, toneMapped: false };
          const coords = new T.Float32BufferAttribute(xyz, 3);
          const lines = new T.LineSegments(new T.BufferGeometry().setAttribute('position', coords), new T.LineBasicMaterial(flags));
          const dots = new T.Points(new T.BufferGeometry().setAttribute('position', coords.clone()),
            new T.PointsMaterial({ ...flags, size: 5, sizeAttenuation: false }));
          lines.renderOrder = 10;
          dots.renderOrder = 11;
          mesh.add(lines, dots);
          markers.push(lines, dots);
        }
      }
    }

    function style(options: DisplayOptions) {
      if (!options.pose?.speaking) speechStart = undefined;
      markEdges(options.defects);
      if (helper) {
        const p = options.pose;
        helper.visible = !!p?.skeleton;
        for (const bone of helper.bones) {
          bone.rotation.set(0, 0, 0);
          if (p && bone.name === p.joint) {
            const angle = T.MathUtils.degToRad(p.degrees);
            if (p.joint === 'head') bone.rotation.y = angle;
            else bone.rotation.x = p.joint.endsWith('Forearm') ? -angle : angle;
          }
        }
      }
      for (const [mesh, original] of originals) {
        if (mesh.morphTargetInfluences && mesh.morphTargetDictionary) {
          for (const [name, index] of Object.entries(mesh.morphTargetDictionary)) {
            mesh.morphTargetInfluences[index] = options.pose?.weights?.[name] ?? 0;
          }
        }
        const active = options.shading === 'Cel' && !options.wireframe;
        const pass = passes.get(mesh);
        pass?.update(active ? options.cel ?? defaultCel : undefined);
        mesh.material = options.wireframe ? wire : options.shading === 'Clay' ? clay :
          active && pass ? pass.fill : original;
      }
      needsRender = true;
    }

    function frame(angle?: CameraAngle, target = bounds) {
      if (!target) return;
      const direction = angle ? new T.Vector3(...directions[angle]) : camera.position.clone().sub(controls.target).normalize();
      const vertical = T.MathUtils.degToRad(camera.fov / 2);
      const horizontal = Math.atan(Math.tan(vertical) * camera.aspect);
      const fit = target.radius / Math.sin(Math.min(vertical, horizontal));
      controls.enableDamping = false;
      controls.update();
      controls.target.copy(target.center);
      camera.position.copy(target.center).addScaledVector(direction, fit * 1.12);
      controls.update();
      controls.enableDamping = true;
    }
    const face = () => frame('front', faceBounds);

    function show(object: T.Object3D, animations: T.AnimationClip[]) {
      if (disposed) { disposeModel(object); return; }
      const stats: MeshStats = { vertices: 0, triangles: 0 };
      object.traverse(node => {
        if (!(node instanceof T.Mesh)) return;
        if (node instanceof T.SkinnedMesh) stats.joints = node.skeleton.bones.length;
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
      if (stats.joints) {
        helper = new T.SkeletonHelper(object);
        helper.renderOrder = 12;
        helper.frustumCulled = false;
        scene.add(helper);
      }
      const previewBox = new T.Box3().setFromObject(group);
      bounds = previewBox.getBoundingSphere(new T.Sphere());
      controls.minDistance = bounds.radius * 0.25;
      controls.maxDistance = bounds.radius * 35;
      grid.position.y = previewBox.min.y - 0.005;
      object.traverse(node => {
        if (node instanceof T.Mesh) originals.set(node, node.material);
        if (node instanceof T.Mesh && node.morphTargetDictionary?.jawOpen !== undefined) {
          const { faceCenter, eyeSpacing } = node.userData;
          if (Array.isArray(faceCenter) && faceCenter.length === 3 && faceCenter.every(Number.isFinite) &&
              Number.isFinite(eyeSpacing) && eyeSpacing > 0) {
            const center = node.localToWorld(new T.Vector3().fromArray(faceCenter));
            stats.hair = node.userData.hairStyle;
            if (frameHair) {
              // Include the crown tuft even on heads with a high forehead.
              const top = previewBox.max.y + (stats.hair ? 0 : 1.2 * eyeSpacing / longest);
              const bottom = center.y - 3.5 * eyeSpacing / longest;
              center.y = (top + bottom) / 2;
              faceBounds = new T.Sphere(center, Math.max((top - bottom) / 2, 4.25 * eyeSpacing / longest));
            } else faceBounds = new T.Sphere(center, 2.45 * eyeSpacing / longest);
            controls.minDistance = faceBounds.radius * 1.2;
            stats.expressions = true;
            const clip = animations.find(a => a.name === 'Speech');
            const track = clip?.tracks.find(t => t.name.endsWith('.morphTargetInfluences'));
            const names = node.morphTargetDictionary;
            if (clip && clip.duration > 0 && track && track.getValueSize() === node.morphTargetInfluences?.length &&
                names.tongueUp !== undefined) {
              speech = { mesh: node, duration: clip.duration,
                sampler: new T.LinearInterpolant(track.times, track.values, track.getValueSize()),
                mouth: ['jawOpen','smile','lipRound','tongueUp'].map(key => names[key]) };
              stats.speech = true;
            }
          }
        }
      });
      // Attach the outline after traversal so it never counts as model geometry.
      for (const [mesh, source] of originals) {
        if (stats.expressions && mesh instanceof T.SkinnedMesh && source instanceof T.MeshStandardMaterial &&
            source.map && mesh.userData.eyeSpacing && mesh.userData.faceCenter) {
          const pass = celPass(mesh, source);
          pass.resize(element.clientWidth, element.clientHeight);
          passes.set(mesh, pass);
          stats.cel = readCel(mesh.userData.skeuosCel);
        }
      }
      style(display.current);
      if (preserveView && orbit.current) {
        camera.position.copy(orbit.current.position);
        controls.target.copy(orbit.current.target);
        controls.update();
      } else if (faceBounds && focusFace.current) face();
      else frame(initialAngle.current);
      onStats(stats);
    }

    if (model) {
      new GLTFLoader().parseAsync(model, '').then(({ scene, animations }) => show(scene, animations)).catch(() => {
        if (!disposed) onError('This GLB could not be opened. Try generating the model again.');
      });
    }

    function resize() {
      const width = element.clientWidth;
      const height = element.clientHeight;
      if (!width || !height) return;
      renderer.setSize(width, height);
      for (const pass of passes.values()) pass.resize(width, height);
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
      needsRender = true;
    }
    const observer = new ResizeObserver(resize);
    observer.observe(element);
    resize();
    const render = () => {
      controls.update();
      if (speech && display.current.pose?.speaking) {
        const now = performance.now() / 1000;
        speechStart ??= now;
        const weights = speech.sampler.evaluate((now - speechStart) % speech.duration);
        for (const i of speech.mouth) speech.mesh.morphTargetInfluences![i] = weights[i];
        needsRender = true;
      }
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
    actions.current = { style, frame, face };
    return () => {
      disposed = true;
      actions.current = null;
      observer.disconnect();
      renderer.setAnimationLoop(null);
      if (preserveView && content) orbit.current = { position: camera.position.clone(), target: controls.target.clone() };
      clearMarkers();
      controls.dispose();
      helper?.dispose();
      for (const pass of passes.values()) pass.dispose();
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
  }, [model, onStats, onError, preserveView, frameHair]);

  useEffect(() => { actions.current?.style({ shading, wireframe, defects, pose, cel }); }, [shading, wireframe, defects, pose, cel]);
  useEffect(() => { actions.current?.frame(); }, [frameRequest]);
  useEffect(() => { if (faceRequest) actions.current?.face(); }, [faceRequest]);
  useEffect(() => {
    initialAngle.current = viewRequest?.angle;
    if (viewRequest) actions.current?.frame(viewRequest.angle);
  }, [viewRequest]);
  return <>
    <div className="viewport-canvas" ref={host} aria-label="Interactive 3D viewport"/>
    <canvas className="axis-gizmo" ref={axes} width={128} height={128} role="img" aria-label="Viewport axes"/>
  </>;
}
