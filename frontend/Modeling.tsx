import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { IterationPanel } from './IterationPanel';
import { Box, Plus, X } from 'lucide-react';
import type { Asset } from './main';
import mount from '../geometry/examples/bracket.json';
import lock from '../geometry/examples/lock.json';

type Section = typeof lock.sections[number];
type Extrusion = typeof lock & { kind: 'extrude.v1' };
type Assembly = { kind: 'assembly.v1'; steps: { id: string; op: string }[]; output: string };
type MeshAction = { op: string; [key: string]: unknown };
type MeshRecipe = { kind: 'mesh.v1'; source: string; edits: MeshAction[] };
const tools = { extrudeFace: 'Extrude face', bevelFace: 'Bevel face', rebuild: 'Rebuild patch', fit: 'Check fit', attach: 'Attach solid', cut: 'Cut solid' };
type Recipe = Assembly | Extrusion | MeshRecipe | { kind: 'region.v1'; source: string; operation: string; strength: number; brush: { camera: string } };
export type Design = { recipe: Recipe; sourceId: string | null };
type Preview = {
  recipe: Recipe; images: string[]; before?: string[]; detail?: [string, string]; checksum: string;
  readOnly: boolean; checks?: string[];
  parts?: { name: string; sizeMm: number[]; volumeMm3: number }[];
  inspection: { triangles: number; vertices: number; quality: { components: number; boundaryEdges: number; nonManifoldEdges: number } };
};
const fields = ['y', 'width', 'depth', 'x', 'z'] as const;
const clayViews = ['Front', 'Side +X', 'Rear', 'Side −X'];
const png = (frame: string) => 'data:image/png;base64,' + frame;
const format = (recipe: Recipe) => recipe.kind === 'assembly.v1'
  ? '{\n  "kind": "assembly.v1",\n  "steps": [\n    ' + recipe.steps.map(s => JSON.stringify(s)).join(',\n    ') +
    '\n  ],\n  "output": ' + JSON.stringify(recipe.output) + '\n}'
  : JSON.stringify(recipe, null, 2);
const bracket: Assembly = { ...mount, kind: 'assembly.v1' };
const hair: Extrusion = { ...lock, kind: 'extrude.v1' };
const basic = (round: boolean): Extrusion => ({
  kind: 'extrude.v1', profile: round ? 'ellipse' : 'rectangle', segments: round ? 48 : 4, subdivisions: 0,
  sections: [0, 20].map(y => ({ y, width: 40, depth: round ? 40 : 30, x: 0, z: 0 })),
});
const presets = { Bracket: bracket, 'Hair lock': hair, Box: basic(false), Cylinder: basic(true) };

function Sections({ part, change }: { part: Extrusion; change: (part: Extrusion) => void }) {
  const rows = part.sections;
  function update(index: number, key: keyof Section, value: number) {
    change({ ...part, sections: rows.map((s, i) => i === index ? { ...s, [key]: value } : s) });
  }
  return <>
    <div className="part-options">
      <label>Profile<select value={part.profile} onChange={e => change({ ...part, profile: e.target.value, segments: e.target.value === 'rectangle' ? 4 : 32 })}>
        <option value="ellipse">Ellipse</option><option value="rectangle">Rectangle</option>
      </select></label>
      <label>Segments<input type="number" min={part.profile === 'rectangle' ? 4 : 8} max={128} step={4} value={part.segments || ''}
        disabled={part.profile === 'rectangle'} onChange={e => change({ ...part, segments: +e.target.value })}/></label>
      <label>Subdivisions<select value={part.subdivisions} onChange={e => change({ ...part, subdivisions: +e.target.value })}>
        {[0,1,2,3].map(n => <option key={n}>{n}</option>)}
      </select></label>
    </div>
    <h2>Sections · mm</h2>
    <p className="field-hint">Set Y from bottom to top. Shift the center with X and Z.</p>
    <div className="section-grid">
      {['Y','Width','Depth','X','Z',''].map(key => <small key={key}>{key}</small>)}
      {rows.map((s,i) => <div key={i} className="section-row">
        {fields.map(key => <input key={key} type="number" step="any" aria-label={'Section ' + (i+1) + ' ' + key}
          value={Number.isFinite(s[key]) ? s[key] : ''} onChange={e => update(i, key, e.target.valueAsNumber)}/>)}
        <button aria-label={'Remove section ' + (i+1)} disabled={rows.length <= 2}
          onClick={() => change({ ...part, sections: rows.filter((_,j) => i !== j) })}><X size={13}/></button>
      </div>)}
    </div>
    <button className="add-section" disabled={rows.length >= 32} onClick={() => {
      const last = rows[rows.length-1];
      change({ ...part, sections: [...rows, { ...last, y: last.y + 5 }] });
    }}><Plus size={14}/> Add section</button>
  </>;
}

export function Modeling({ initial, selected, close, saved, choose, loaded }: {
  choose: () => Promise<string | null>; loaded?: string;
  initial?: Design; selected: Asset | null; close: () => void; saved: (asset: Asset) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [fitting, setFitting] = useState(false);
  const [tool, setTool] = useState('extrudeFace');
  const [amount, setAmount] = useState(2);
  const [ticket] = useState(() => crypto.randomUUID());
  const [recipe, setRecipe] = useState<Recipe>(initial?.recipe ?? bracket);
  const [raw, setRaw] = useState(format(recipe));
  const [jsonMode, setJsonMode] = useState(recipe.kind !== 'extrude.v1');
  const [preview, setPreview] = useState<Preview>();
  const [dirty, setDirty] = useState(true);
  const [before, setBefore] = useState(false);
  const [angle, setAngle] = useState(0);
  const [zoom, setZoom] = useState(1);
  const focus = preview?.recipe.kind === 'region.v1'
    ? ['front','positiveX','rear','negativeX'].indexOf(preview.recipe.brush.camera) : -1;
  const detail = angle === focus && zoom > 1 ? preview?.detail?.[before ? 0 : 1] : undefined;
  const [pending, setPending] = useState('Opening…');
  const [error, setError] = useState('');
  const busy = !!pending;
  const frames = before ? preview?.before : preview?.images;
  const info = preview?.inspection;
  const cameras = preview?.parts ? ['3D', 'Front', 'Side +X', 'Top'] : clayViews;
  const sourceId = initial?.sourceId ?? selected?.id ?? null;
  function invalidate() { setDirty(true); setBefore(false); setError(''); }
  function change(next: Recipe) { invalidate(); setRecipe(next); setRaw(format(next)); }
  async function render(next: Recipe, expected?: string) {
    invalidate();
    setPending('Building and checking geometry…');
    try {
      const design = { recipe: next, sourceId: next.kind === 'region.v1' || next.kind === 'mesh.v1' ? sourceId : null };
      const result = await invoke<Preview>('preview_design', { design, ticket, expected: expected ?? null });
      if (result.recipe.kind === 'region.v1') {
        setAngle(['front','positiveX','rear','negativeX'].indexOf(result.recipe.brush.camera));
        setZoom(4);
      } else { setZoom(1); if (result.recipe.kind !== preview?.recipe.kind) setAngle(0); }
      setPreview(result);
      setRecipe(result.recipe);
      if (result.recipe.kind !== 'extrude.v1') setJsonMode(true);
      setRaw(format(result.recipe));
      setDirty(false);
    } catch (e) { setError(String(e)); }
    finally { setPending(''); }
  }
  const editing = recipe.kind === 'mesh.v1' && preview?.recipe.kind === 'mesh.v1';
  const last = recipe.kind === 'mesh.v1' ? recipe.edits[recipe.edits.length - 1] : undefined;
  const canPick = editing && (!dirty || (!!error && raw === format(recipe))) && !busy && !before && last?.op !== 'fit';
  function meshStep(action?: MeshAction) {
    if (recipe.kind !== 'mesh.v1') return;
    const edits = recipe.edits.filter(e => e.op !== 'inspect');
    if (action) edits.push(action);
    else edits.pop();
    void render({ ...recipe, edits: edits.length ? edits : [{ op: 'inspect' }] });
  }
  function pickFace(event: React.MouseEvent<HTMLImageElement>) {
    if (!canPick) return;
    const box = event.currentTarget.getBoundingClientRect();
    const size = Math.min(box.width, box.height);
    const x = Math.floor(((event.clientX - box.left - box.width / 2) / size + 0.5) * 384);
    const y = Math.floor(((event.clientY - box.top - box.height / 2) / size + 0.5) * 384);
    if (Math.min(x, y) < 0 || Math.max(x, y) >= 384) return;
    const pick = { camera: ['front','positiveX','rear','negativeX'][angle], x, y };
    if (tool === 'rebuild') meshStep({ op: tool, brush: { ...pick, radius: amount }, strength: 0.45 });
    else if (tool === 'extrudeFace' || tool === 'bevelFace') {
      meshStep({ op: tool, pick, distanceMm: amount, ...(tool === 'bevelFace' ? { inset: 0.3 } : {}) });
    } else {
      meshStep({ op: tool, pick, steps: [{ op: 'sphere', id: 'tip', diameter: amount, segments: 24 }], output: 'tip' });
    }
  }
  function build() {
    if (!jsonMode) {
      if (recipe.kind === 'extrude.v1' && recipe.sections.some(s => fields.some(k => !Number.isFinite(s[k])))) {
        setError('Fill in all section dimensions.'); return;
      }
      void render(recipe); return;
    }
    try {
      const input = JSON.parse(raw);
      const next = input?.recipe ?? input;
      if (!['assembly.v1', 'extrude.v1', 'region.v1', 'mesh.v1'].includes(next?.kind)) throw Error('Paste an assembly, extrusion, mesh or region recipe.');
      void render(next, input?.recipe ? input.checksum : undefined);
    } catch (e) { setError(String(e)); }
  }
  useEffect(() => {
    const node = dialog.current!;
    node.showModal();
    let active = true;
    invoke('refinement_session', { ticket, active: true })
      .then(() => { if (active) void render(recipe); })
      .catch(e => { if (active) { setError(String(e)); setPending(''); } });
    return () => {
      active = false; node.close();
      void invoke('refinement_session', { ticket, active: false }).catch(() => {});
    };
  }, [ticket]);
  async function save() {
    setPending('Saving…');
    try { saved(await invoke<Asset>('save_refinement', { ticket })); }
    catch (e) { setPending(''); setError(String(e)); setDirty(true); }
  }
  return <dialog ref={dialog} className="cleanup-preview region-editor modeling" aria-labelledby="modeling-heading"
    onCancel={e => { e.preventDefault(); if (pending !== 'Saving…') close(); }}>
    <header className="repair-controls">
      <h2 id="modeling-heading"><Box size={16}/> Skeuos modeling · 8</h2>
      <button disabled={busy || dirty || !preview} aria-pressed={fitting} onClick={() => setFitting(!fitting)}>{fitting ? 'Back to modeling' : 'Fit to references'}</button>
      {!fitting && <>
      {preview?.before && <>
        <button aria-pressed={before} onClick={() => setBefore(true)}>Before</button>
        <button aria-pressed={!before} onClick={() => setBefore(false)}>After</button>
      </>}
      <button disabled={busy || recipe.kind !== 'extrude.v1' || (jsonMode && dirty)}
        aria-pressed={!jsonMode} onClick={() => setJsonMode(false)}>Dimensions</button>
      <button disabled={busy} aria-pressed={jsonMode} onClick={() => setJsonMode(true)}>Recipe JSON</button>
      </>}
    </header>
    {preview && <div className="region-layout" hidden={!fitting}>
      <IterationPanel ticket={ticket} checksum={preview.checksum} images={preview.images} loaded={loaded}
        choose={choose} busy={busy} pending={setPending} close={() => setFitting(false)}
        canFit={recipe.kind === 'extrude.v1' || (recipe.kind === 'assembly.v1' && recipe.steps.some(s => s.id === recipe.output && ['box','cylinder','extrude'].includes(s.op)))}
        preview={(winner, checksum) => { setFitting(false); void render(winner, checksum); }}/>
    </div>}
    <div className="region-layout" hidden={fitting}>
      <div className="region-views">
        <div className="region-canvas">
          {frames && <img src={png(detail ?? frames[angle])} draggable={false} onClick={pickFace} style={{ cursor: canPick ? 'crosshair' : undefined, transform: detail && zoom === 4 ? 'scale(2)' : undefined }} alt={cameras[angle] + ' clay preview'}/>}
          {preview?.detail && angle === focus && <button className="region-zoom" onClick={() => setZoom(zoom === 4 ? 1 : zoom * 2)}>{zoom}×</button>}
          {(pending || dirty) && <span role="status">{pending || (error && canPick ? 'Previous preview · try another pick' : 'Previous preview · rebuild to update')}</span>}
        </div>
        <div className="region-thumbs">{cameras.map((name,i) => <button key={name} aria-pressed={angle === i}
          onClick={() => setAngle(i)}>{frames && <img src={png(frames[i])} alt=""/>}{name}</button>)}</div>
      </div>
      <div className="region-settings">
        <fieldset disabled={busy}>
          <div className="part-presets">{Object.entries(presets).map(([name, part]) =>
            <button key={name} onClick={() => { setJsonMode(part.kind !== 'extrude.v1'); change(part); void render(part); }}>{name}</button>)}</div>
          <button disabled={!sourceId} onClick={() => void render({ kind: 'mesh.v1', source: '', edits: [{ op: 'inspect' }] })}>
            {editing ? 'Reset mesh edits' : sourceId ? 'Edit source mesh' : 'Select a library model to edit'}
          </button>
          {editing && <>
            <div className="mesh-tools">
              <select aria-label="Mesh operation" value={tool} onChange={e => { setTool(e.target.value); setAmount(e.target.value === 'rebuild' ? 8 : 2); }}>
                {Object.entries(tools).map(([id, name]) => <option key={id} value={id}>{name}</option>)}
              </select>
              <label>{tool === 'rebuild' ? 'Radius %' : tool.endsWith('Face') ? 'Height mm' : 'Diameter mm'}
                <input type="number" min={tool === 'rebuild' ? 1 : 0.01} step="any" value={amount || ''} onChange={e => setAmount(+e.target.value)}/>
              </label>
            </div>
            <p className="field-hint">{last?.op === 'fit' ? 'Teal shows the tool. Check the overlap below.' : 'Click a surface in the current preview. Solid tools start as a sphere. Edit the JSON for custom shapes.'}</p>
            <div className="part-options">
              <button disabled={!canPick} onClick={() => meshStep({ op: 'subdivide', levels: 1 })}>Subdivide</button>
              <button disabled={last?.op === 'inspect'} onClick={() => meshStep()}>Undo step</button>
              {last?.op === 'fit' && <button disabled={dirty || before} onClick={() => {
                if (recipe.kind === 'mesh.v1') void render({ ...recipe, edits: [...recipe.edits.slice(0,-1), { ...last, op: 'attach' }] });
              }}>Attach</button>}
            </div>
            {preview?.checks?.map((check, i) => <small className="region-count" key={i}>{check}</small>)}
          </>}
          {recipe.kind === 'assembly.v1' && <label>Output · {recipe.steps.length} steps
            <select disabled={dirty} value={recipe.output} onChange={e => void render({ ...recipe, output: e.target.value })}>
              {recipe.steps.map((step,i) => <option key={step.id} value={step.id}>{i+1}. {step.id} · {step.op}</option>)}
            </select>
          </label>}
          {jsonMode ? <>
            <p className="field-hint">Edit the script or paste an MCP recipe. Dimensions use mm. Rotations use degrees.</p>
            <textarea className={recipe.kind === 'assembly.v1' || editing ? 'assembly-code' : undefined} aria-label="Modeling recipe" spellCheck={false} maxLength={65536} value={raw}
              onChange={e => { invalidate(); setRaw(e.target.value); }}/>
          </> : recipe.kind === 'extrude.v1' && <Sections part={recipe} change={change}/>}
        </fieldset>
        {info && !dirty && <>
          <p className="region-count">{info.vertices.toLocaleString()} vertices · {info.triangles.toLocaleString()} triangles</p>
          <p>{info.quality.components} connected {info.quality.components === 1 ? 'part' : 'parts'} · {info.quality.boundaryEdges} open edges · {info.quality.nonManifoldEdges} non-manifold edges</p>
          {preview?.parts && preview.checks?.map((check, i) => <small key={i}>{check}</small>)}
          {preview?.parts && <div className="assembly-list">
            <strong>{preview.parts.length} named {preview.parts.length === 1 ? 'part' : 'parts'} · X × Y × Z in mm</strong>
            {preview.parts.map(p => <div key={p.name} title={p.volumeMm3.toFixed(1) + ' mm³'}>
              <span>{p.name}</span><small>{p.sizeMm.map(n => +n.toFixed(2)).join(' × ')}</small>
            </div>)}
          </div>}
          <small>Preview checksum · {preview?.checksum}</small>
        </>}
      </div>
    </div>
    {error && <p role="alert">{error}</p>}
    {!fitting && <footer>
      <p className="field-hint">{dirty ? 'Build a preview to check changes.' : preview?.readOnly ? 'Inspection only. Make an edit to save a copy.' : recipe.kind === 'assembly.v1' ? 'Check overlap warnings and clearances before use.' : recipe.kind === 'extrude.v1' ? 'Creates a separate part in your library.' : 'Saves a separate revision of the original.'}</p>
      <button disabled={pending === 'Saving…'} onClick={close}>Cancel</button>
      <button className={dirty ? 'primary' : ''} disabled={busy} onClick={build}>Build preview</button>
      <button className="primary" disabled={busy || dirty || !preview || preview.readOnly || before} onClick={save}>Save as new model</button>
    </footer>}
  </dialog>;
}
