import * as T from 'three';

export function studioColors() {
  const css = getComputedStyle(document.documentElement);
  const read = (token: string) => new T.Color(css.getPropertyValue(token).trim());
  return { viewport: read('--viewport'), grid: read('--grid'), surface: read('--foreground') };
}

export function addLighting(scene: T.Scene) {
  scene.add(new T.HemisphereLight(0xffffff, 0x777777, 1.55));
  const key = new T.DirectionalLight(0xffffff, 2.2);
  key.position.set(3, 5, 4);
  const fill = new T.DirectionalLight(0xffffff, 0.8);
  fill.position.set(-4, 2, -3);
  scene.add(key, fill);
}

export function disposeModel(object: T.Object3D) {
  const geometries = new Set<T.BufferGeometry>();
  const materials = new Set<T.Material>();
  const textures = new Set<T.Texture>();
  object.traverse(node => {
    if (!(node instanceof T.Mesh)) return;
    if (node instanceof T.SkinnedMesh) node.skeleton.dispose();
    geometries.add(node.geometry);
    for (const material of Array.isArray(node.material) ? node.material : [node.material]) {
      materials.add(material);
      for (const value of Object.values(material)) {
        if (value instanceof T.Texture) textures.add(value);
      }
    }
  });
  for (const texture of textures) {
    if (texture.image instanceof ImageBitmap) texture.image.close();
    texture.dispose();
  }
  for (const material of materials) material.dispose();
  for (const geometry of geometries) geometry.dispose();
}
