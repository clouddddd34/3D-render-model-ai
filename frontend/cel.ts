import * as T from 'three';

export interface Cel { light: number; threshold: number; softness: number; outline: number }
export const defaultCel: Cel = { light: -38, threshold: 0.36, softness: 0.08, outline: 1.5 };
export const celRanges = [
  ['light', 'Light direction', -90, 90, 1, '°'],
  ['threshold', 'Shadow edge', 0.05, 0.85, 0.01, ''],
  ['softness', 'Softness', 0.01, 0.32, 0.01, ''],
  ['outline', 'Outline', 0, 3, 0.1, ' px'],
] as const;

export function readCel(input: unknown): Cel | undefined {
  if (!input || typeof input !== 'object') return;
  const result = { ...defaultCel };
  for (const [key, , min, max] of celRanges) {
    const n = (input as Partial<Cel>)[key];
    if (typeof n !== 'number' || !Number.isFinite(n) || n < min || n > max) return;
    result[key] = n;
  }
  return result;
}

// Both passes use the same relative morphs and bone matrices. Simplify
// only the lighting normal on the front of the face, before skinning.
const vertexShader = `
  #include <common>
  #include <morphtarget_pars_vertex>
  #include <skinning_pars_vertex>
  uniform vec3 center;
  uniform float spacing;
  uniform vec2 screenSize;
  uniform float widthPx;
  varying vec3 vShade;
  varying vec3 vSurface;
  varying vec3 vLocal;
  varying vec2 vAtlas;
  void main() {
    #include <beginnormal_vertex>
    #include <morphnormal_vertex>
    #include <skinbase_vertex>
    vLocal = (position - center) / spacing;
    vec3 geometric = objectNormal;
    #ifndef INK
      vec2 q = vLocal.xy;
      float face = (1.0 - smoothstep(0.85, 1.42, length(q)))
        * smoothstep(0.12, 0.7, normal.z);
      vec3 guide = normalize(vec3(q.x, q.y * 0.83, 1.23));
      objectNormal = mix(objectNormal, guide, 0.69 * face);
    #endif
    #include <skinnormal_vertex>
    #ifdef USE_SKINNING
      geometric = mat3(skinMatrix) * geometric;
    #endif
    vSurface = normalize(normalMatrix * geometric);
    #include <begin_vertex>
    #include <morphtarget_vertex>
    #include <skinning_vertex>
    #include <project_vertex>
    vShade = normalize(normalMatrix * objectNormal);
    vAtlas = uv;
    #ifdef INK
      // Offset after projection for a constant line width at any zoom.
      vec2 dir = vShade.xy + vShade.z * mvPosition.xy / max(0.001, -mvPosition.z);
      gl_Position.xy += dir / max(0.15, length(dir)) * 2.0 * widthPx * gl_Position.w / screenSize;
    #endif
  }
`;

const fragmentShader = `
  uniform sampler2D atlas;
  uniform vec3 pigment;
  uniform vec3 keyLight;
  uniform float edge;
  uniform float softness;
  uniform vec2 atlasSize;
  uniform vec2 iris;
  uniform vec2 hair;
  uniform vec3 hairTint;
  varying vec3 vShade;
  varying vec3 vSurface;
  varying vec3 vLocal;
  varying vec2 vAtlas;
  void main() {
    #ifdef INK
      // The folded lid and lip returns already carry their own line work.
      if (vLocal.z > -0.48 && length(vLocal.xy) < 0.94) discard;
      gl_FragColor = vec4(0.024, 0.011, 0.031, 1.);
    #else
      vec3 albedo = texture2D(atlas, vAtlas).rgb * pigment;
      vec3 n = normalize(vShade);
      float d = dot(n, keyLight);
      float band = max(softness, fwidth(d) * 0.65);
      float lit = smoothstep(edge - band, edge + band, d);
      vec3 shade = mix(vec3(0.62, 0.49, 0.59), vec3(1.055, 1.03, 1.01), lit);
      vec3 color = albedo * shade;
      // Keep a small secondary shadow under the nose, even when both
      // cheeks are fully lit. Use the animated sculpt for this detail.
      vec3 surface = normalize(vSurface);
      float face = (1. - smoothstep(0.72, 1.04, length(vLocal.xy))) * smoothstep(-0.55, -0.22, vLocal.z);
      float relief = 1. - smoothstep(0.24, 0.69, dot(surface, keyLight));
      float bridge = 1. - smoothstep(0.04, 0.21, length(vec2(vLocal.x, (vLocal.y + 0.10) * 0.86)));
      float under = 1. - smoothstep(-0.42, -0.08, surface.y);
      color *= 1. - face * (0.10 * relief + 0.18 * bridge * under);
      color += face * bridge * 0.055 * smoothstep(0.90, 0.99, dot(surface, keyLight));
      float rim = smoothstep(0.63, 0.96, 1.0 - abs(n.z)) * smoothstep(-0.2, 0.55, d);
      color += vec3(0.15, 0.11, 0.105) * rim;
      // Hair is appended below the two optional 224px eye charts.
      vec2 texel = vAtlas * atlasSize - vec2(0., hair.x - 448.);
      if (texel.y >= 448. && hair.x < atlasSize.y) {
        float t = (texel.y - 460.) / 296.;
        float u = (mod(texel.x, 64.) - 32.) / 27.;
        vec3 halfVector = normalize(keyLight + vec3(0.,0.,1.));
        float arc = t - 0.46 - 0.16 * dot(surface, halfVector) + 0.04 * u*u;
        float streak = (1. - smoothstep(0.008, 0.049, abs(arc))) * smoothstep(0.25, 0.92, dot(surface, halfVector));
        color = albedo * mix(vec3(0.48,0.45,0.58),vec3(1.08),lit);
        if (texel.x < 448.) color = mix(color,hairTint,streak * hair.y * 0.48);
      } else if (iris.x > 0. && texel.y >= 0. && texel.x < 448.) {
        vec2 q = (vec2(texel.x, mod(texel.y, 224.)) - vec2(224., 94.)) / 420.;
        q.x -= texel.y < 224. ? 0.012 : -0.012;
        vec2 eye = (q - vec2(0., 0.024)) / (iris.x * vec2(0.203, 0.215));
        vec2 glint = eye - vec2(keyLight.x * 0.53 - n.x * 0.26, -0.23 + n.y * 0.16);
        color = mix(color, albedo, 0.70);
        float glow = exp(-dot(glint, glint) * 56.) * (1.0 - smoothstep(0.83, 1., length(eye)));
        color = mix(color, vec3(1.), glow * iris.y * 0.64);
      }
      gl_FragColor = vec4(color, 1.);
    #endif
    #include <colorspace_fragment>
  }
`;

export function celPass(mesh: T.SkinnedMesh, source: T.MeshStandardMaterial) {
  const { faceCenter, eyeSpacing, eyeStyle, hairStart, hairStyle } = mesh.userData;
  const map = source.map!;
  const image = map.image as { width: number; height: number };
  const uniforms = {
    atlas: { value: map }, pigment: { value: source.color },
    center: { value: new T.Vector3().fromArray(faceCenter) }, spacing: { value: eyeSpacing },
    keyLight: { value: new T.Vector3() }, edge: { value: 0 }, softness: { value: 0 },
    widthPx: { value: 0 }, screenSize: { value: new T.Vector2(1, 1) },
    atlasSize: { value: new T.Vector2(image.width, image.height) },
    hair: { value: new T.Vector2(hairStart?.[2] ?? image.height, hairStyle?.shine ?? 0) },
    hairTint: { value: new T.Color().fromArray(hairStyle?.highlight ?? [255,255,255]).multiplyScalar(1/255).convertSRGBToLinear() },
    iris: { value: new T.Vector2(
      Number.isFinite(eyeStyle?.size) ? eyeStyle.size : 0,
      Number.isFinite(eyeStyle?.shine) ? eyeStyle.shine : 0,
    ) },
  };
  const params = { vertexShader, fragmentShader, uniforms, toneMapped: false };
  const fill = new T.ShaderMaterial(params);
  const ink = new T.ShaderMaterial({ ...params, defines: { INK: 1 }, side: T.BackSide,
    polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
  const outline = new T.SkinnedMesh(mesh.geometry, ink);
  outline.bind(mesh.skeleton, mesh.bindMatrix);
  outline.morphTargetInfluences = mesh.morphTargetInfluences;
  outline.frustumCulled = false;
  outline.renderOrder = mesh.renderOrder + 1;
  outline.visible = false;
  mesh.add(outline);
  return {
    fill,
    resize(w: number, h: number) { uniforms.screenSize.value.set(Math.max(1,w), Math.max(1,h)); },
    update(style?: Cel) {
      outline.visible = !!style && style.outline > 0;
      if (!style) return;
      const angle = T.MathUtils.degToRad(style.light);
      uniforms.keyLight.value.set(Math.sin(angle), 0.46, Math.cos(angle)).normalize();
      uniforms.edge.value = style.threshold;
      uniforms.softness.value = style.softness;
      uniforms.widthPx.value = style.outline;
    },
    dispose() {
      outline.removeFromParent();
      ink.dispose();
      fill.dispose();
    },
  };
}
