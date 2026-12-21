import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import * as T from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { addLighting, disposeModel, studioColors } from './scene';

let queue = Promise.resolve();
let renderer: T.WebGLRenderer | undefined;

async function renderThumbnail(id: string) {
  const bytes = await invoke<ArrayBuffer>('read_model', { id });
  const { scene: model } = await new GLTFLoader().parseAsync(bytes, '');
  try {
    if (!renderer) {
      renderer = new T.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
      renderer.setSize(176, 104);
      renderer.setClearColor(studioColors().viewport);
      renderer.toneMapping = T.ACESFilmicToneMapping;
    }
    const scene = new T.Scene();
    scene.add(model);
    addLighting(scene);
    const box = new T.Box3().setFromObject(model);
    const sphere = box.getBoundingSphere(new T.Sphere());
    if (!Number.isFinite(sphere.radius) || sphere.radius <= 0) throw new Error('Empty model');
    const height = sphere.radius * 1.12;
    const width = height * 176 / 104;
    const camera = new T.OrthographicCamera(-width, width, height, -height, 0.01, height * 10 + 1);
    camera.position.copy(new T.Vector3(0.55, 0.35, 1).normalize())
      .multiplyScalar(height * 4 + 0.1).add(sphere.center);
    camera.lookAt(sphere.center);
    renderer.render(scene, camera);
    return renderer.domElement.toDataURL('image/png');
  } finally {
    disposeModel(model);
  }
}

export function useThumbnail(id: string) {
  const ref = useRef<HTMLSpanElement>(null);
  const [thumbnail, setThumbnail] = useState<string | null>();
  useEffect(() => {
    let active = true;
    const element = ref.current;
    if (!element) return;
    const observer = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      observer.disconnect();
      // Use the same WebGL renderer for all visible tiles, one GLB at a time.
      queue = queue.then(async () => {
        if (!active) return;
        try {
          const url = await renderThumbnail(id);
          if (active) setThumbnail(url);
        } catch {
          if (active) setThumbnail(null);
        }
      });
    });
    observer.observe(element);
    return () => { active = false; observer.disconnect(); };
  }, [id]);
  return { ref, thumbnail };
}
