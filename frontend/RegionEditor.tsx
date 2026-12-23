import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Crosshair, X } from 'lucide-react';
import type { CameraAngle } from './Viewport';
import type { Asset } from './main';

const cameras: CameraAngle[] = ['front', 'positiveX', 'rear', 'negativeX'];
const labels = ['Front', 'Side +X', 'Rear', 'Side −X'];
const tools = {
  smooth: ['Smooth surface', 'Soften noise while protecting creases and open edges.'],
  hair: ['Hair cleanup', 'Smooth hanging locks over multiple passes. Reshape eligible triangles inside the brush.'],
  guidedHair: ['Hair · match sheet', 'Guide hair with front, left-facing profile and rear in one row. Choose an outer edge.'],
  sculpt: ['Sculpt volume', 'Push the surface outward. Start at low strength and check the silhouette.'],
  define: ['Define detail', 'Sharpen existing contours on a face or hand.'],
  inflate: ['Add volume', 'Lift a cheek, fingertip or other small feature.'],
  fitSheet: ['Fit turnaround sheet', 'Use one sheet with front, left-facing profile and rear in that order. Select an outer edge.'],
  fit: ['Fit outlines', 'Use matching poses. Pair front or rear with a side. +X faces left. Select an outer edge.'],
};
type Tool = keyof typeof tools;
type Brush = { camera: CameraAngle; x: number; y: number; radius: number };
type Report = {
  detail: string | null; originalDetail: string | null; changes: string | null; passes: number; flips: number;
  images: string[]; selected: number; moved: number; fragments: number; detachedTriangles: number;
  normalAngle: [number, number] | null; maxShiftPercent: number; fitError: [number, number] | null;
};
const png = (data: string) => 'data:image/png;base64,' + data;

export function RegionEditor({ asset, front, choose, close, saved }: {
  asset: Asset; front?: string; choose: () => Promise<string | null>;
  close: () => void; saved: (asset: Asset) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const settings = useRef<HTMLDivElement>(null);
  const [ticket] = useState(() => crypto.randomUUID());
  const [original, setOriginal] = useState<Report>();
  const [selection, setSelection] = useState<Report>();
  const [candidate, setCandidate] = useState<Report>();
  const [mode, setMode] = useState<'before' | 'mask' | 'after' | 'movement'>('before');
  const [tool, setTool] = useState<Tool>('smooth');
  const [brush, setBrush] = useState<Brush>();
  const [radius, setRadius] = useState(8);
  const [strength, setStrength] = useState(75);
  const [sheet, setSheet] = useState<string>();
  const [files, setFiles] = useState<Partial<Record<CameraAngle, string>>>({ front });
  const [zoom, setZoom] = useState(1);
  const [angle, setAngle] = useState(0);
  const [pending, setPending] = useState('Rendering four views…');
  const [error, setError] = useState('');
  const busy = !!pending;
  const focused = brush && cameras[angle] === brush.camera ? brush : undefined;
  const sheetTool = tool === 'fitSheet' || tool === 'guidedHair';
  const shown = mode === 'before' ? original : mode === 'mask' ? selection : candidate;
  const detailImage = mode === 'movement' ? candidate?.changes : mode === 'before' ? selection?.originalDetail : shown?.detail;
  const useDetail = focused && detailImage && zoom > 1;
  const magnify = { transform: 'scale(' + (useDetail ? zoom / 2 : zoom) + ')' };
  function compare(next: typeof mode) {
    if (next === 'movement' && brush) {
      setAngle(cameras.indexOf(brush.camera));
      setZoom(z => Math.max(2, z));
    }
    setMode(next);
  }
  const references = cameras.flatMap(camera => files[camera] ? [{ camera, path: files[camera] }] : []);
  const ready = sheetTool ? !!sheet : tool !== 'fit' || ((files.front || files.rear) && (files.positiveX || files.negativeX));

  useEffect(() => {
    const node = dialog.current!;
    node.showModal();
    let active = true;
    invoke('refinement_session', { ticket, active: true }).then(() =>
      invoke<Report>('review_region', { ticket, id: asset.id,
        request: { operation: 'inspect', brush: null, strength: 1, references: [] } }))
      .then(report => { if (active) setOriginal(report); })
      .catch(e => { if (active) setError(String(e)); })
      .finally(() => { if (active) setPending(''); });
    return () => {
      active = false;
      node.close();
      void invoke('refinement_session', { ticket, active: false }).catch(() => {});
    };
  }, [asset.id, ticket]);

  useEffect(() => {
    if (!settings.current || pending) return;
    if (error || (candidate && mode === 'after')) settings.current.scrollTop = settings.current.scrollHeight;
    if (mode === 'movement') settings.current.scrollTop = 0;
  }, [candidate, mode, error, pending]);

  function resetPreview() {
    setError('');
    setCandidate(undefined);
    setMode(selection ? 'mask' : 'before');
  }
  async function run(point: Brush, preview: boolean) {
    resetPreview();
    setPending(preview ? 'Checking edit…' : 'Selecting surface…');
    try {
      const result = await invoke<Report>('review_region', { ticket, id: asset.id, request: {
        brush: point, operation: preview ? tool : 'inspect', strength: strength / 100,
        references: preview && sheetTool ? [{ camera: 'front', path: sheet }] :
          preview && tool === 'fit' ? references : [],
      } });
      if (preview) { setCandidate(result); setMode('after'); }
      else { setBrush(point); setSelection(result); setMode('mask'); setAngle(cameras.indexOf(point.camera)); setZoom(z => Math.max(2, z)); }
    } catch (e) {
      if (!preview) { setZoom(1); setSelection(undefined); setBrush(undefined); setMode('before'); }
      setError(String(e));
    } finally { setPending(''); }
  }
  async function save() {
    setPending('Saving…');
    try { saved(await invoke<Asset>('save_refinement', { ticket })); }
    catch (e) { setError(String(e)); setPending(''); setCandidate(undefined); setMode('mask'); }
  }
  return <dialog className="cleanup-preview region-editor" ref={dialog} aria-labelledby="region-heading"
    onCancel={e => { e.preventDefault(); if (pending !== 'Saving…') close(); }}>
    <header className="repair-controls">
      <h2 id="region-heading"><Crosshair size={16}/> Skeuos region editor · 6.5</h2>
      {(['before', 'mask', 'after', 'movement'] as const).map((key, i) =>
        <button key={key} disabled={busy || ![original, selection, candidate, candidate?.changes][i]}
          aria-pressed={mode === key} onClick={() => compare(key)}>{['Before', 'Selection', 'After', 'Movement'][i]}</button>)}
    </header>
    <div className="region-layout">
      <div className="region-views">
        <div className="region-canvas">
          {shown && <img style={magnify} alt={labels[angle] + ' clay model'} draggable={false}
            src={png(useDetail ? detailImage! : shown.images[angle])} onClick={e => {
              if (busy) return;
              const box = e.currentTarget.getBoundingClientRect();
              const pixel = (v: number, center: number) =>
                Math.floor(useDetail ? center + 0.5 + (v - 0.5) * 192 : v * 384);
              const x = pixel((e.clientX - box.left) / box.width, focused?.x ?? 192);
              const y = pixel((e.clientY - box.top) / box.height, focused?.y ?? 192);
              if (x >= 0 && x < 384 && y >= 0 && y < 384) void run({ camera: cameras[angle], radius, x, y }, false);
            }}/>}
          <button className="region-zoom" disabled={busy || !focused} title="Select a point on this view for native zoom" onClick={() => setZoom(zoom === 4 ? mode === 'movement' ? 2 : 1 : 2 * zoom)}>{zoom}×</button>
          {pending && <span role="status">{pending}</span>}
        </div>
        <div className="region-thumbs">{labels.map((name, i) =>
          <button key={name} aria-pressed={angle === i} onClick={() => { if (mode === 'movement') setMode('after'); setAngle(i); setZoom(cameras[i] === brush?.camera ? 2 : 1); }}>
            {shown && <img alt="" src={png(shown.images[i])}/>}{name}
          </button>)}</div>
      </div>
      <div className="region-settings" ref={settings}>
        {mode === 'movement' ? <div className="movement-scale">
          <span>Small shift</span><span>Max {candidate?.maxShiftPercent.toPrecision(3)}%</span>
          <div/><small>Gray stays fixed. Colors show distance moved relative to this edit.</small>
        </div> : <p>Click a surface for a detailed view. Compare at the same zoom.</p>}
        <p className="region-count">{selection ? selection.selected.toLocaleString() + ' vertices selected' : 'No selection'}</p>
        {original && original.fragments > 0 && <p className="region-loose">{original.fragments} smaller parts · {original.detachedTriangles.toLocaleString()} triangles in coral</p>}
        <label>Brush radius · {radius}% of model
          <input type="range" min={1} max={40} value={radius} disabled={busy}
            onChange={e => { setRadius(+e.target.value); resetPreview(); }}
            onPointerUp={e => { if (brush) void run({ ...brush, radius: +e.currentTarget.value }, false); }}
            onKeyUp={() => { if (brush && brush.radius !== radius) void run({ ...brush, radius }, false); }}/>
        </label>
        <label>Operation
          <select disabled={busy} value={tool} onChange={e => { setTool(e.target.value as Tool); resetPreview(); }}>
            {Object.entries(tools).map(([key, [name]]) => <option key={key} value={key}>{name}</option>)}
          </select>
        </label>
        <p className="field-hint">{tools[tool][1]}</p>
        {sheetTool && <div className="region-file">
          <button disabled={busy} title={sheet} onClick={async () => {
            const path = await choose();
            if (path) { setSheet(path); resetPreview(); }
          }}>{sheet ? sheet.split(/[\\/]/).pop() : 'Choose turnaround sheet'}</button>
        </div>}
        {tool === 'fit' && cameras.map((camera, i) => {
          const file = files[camera];
          return <div key={camera} className="region-file">
            <button disabled={busy} title={file} onClick={async () => {
              const path = await choose();
              if (path) { setFiles({ ...files, [camera]: path }); resetPreview(); }
            }}>{labels[i]} · {file ? file.split(/[\\/]/).pop() : 'Add image'}</button>
            {file && <button disabled={busy} aria-label={'Clear ' + labels[i]} onClick={() => {
              setFiles({ ...files, [camera]: undefined }); resetPreview();
            }}><X size={12}/></button>}
          </div>;
        })}
        <label>Strength · {strength}%
          <input type="range" min={1} max={100} value={strength} disabled={busy}
            onChange={e => { setStrength(+e.target.value); resetPreview(); }}/>
        </label>
        <button className="full-width" disabled={busy || !ready || !brush || brush.radius !== radius}
          onClick={() => brush && void run(brush, true)}>Preview region edit</button>
        {candidate && <p className="region-count">{candidate.moved.toLocaleString()} vertices moved · max {candidate.maxShiftPercent.toPrecision(3)}% of span</p>}
        {candidate && <p className="field-hint">{candidate.passes} {candidate.passes === 1 ? 'pass' : 'passes'} · {candidate.flips} edge flips</p>}
        {candidate?.normalAngle && <p title="Average angle between adjacent surface normals. Lower values indicate less variation.">Surface variation {candidate.normalAngle.map(n => n.toFixed(2) + '°').join(' → ')}</p>}
        {candidate?.fitError && <p>Outline error (% height) {candidate.fitError.map(n => n.toFixed(6)).join(' → ')}</p>}
        {error && <p role="alert">{error}</p>}
      </div>
    </div>
    <footer>
      <p className="field-hint">Your original stays in the library.</p>
      <button disabled={pending === 'Saving…'} onClick={close}>Cancel</button>
      <button className="primary" disabled={busy || !candidate || mode !== 'after'} onClick={save}>Save edited copy</button>
    </footer>
  </dialog>;
}
