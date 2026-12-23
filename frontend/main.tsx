import { useCallback, useEffect, useRef, useState, type KeyboardEvent as ReactKeyEvent } from 'react';
import { createRoot } from 'react-dom/client';
import { Channel, invoke } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import { ArrowDownToLine, ChevronDown, Frame, Grid3X3, ImagePlus, X } from 'lucide-react';
import { Viewport, type CameraAngle, type Defects, type MeshStats, type Pose, type Shading } from './Viewport';
import { useThumbnail } from './thumbnails';
import { RegionEditor } from './RegionEditor';
import { CelControls, ExpressionControls, FaceAlignment } from './FaceAlignment';
import { defaultCel } from './cel';
import { Modeling, type Design } from './Modeling';
import { AssistantSetup } from './AssistantSetup';
import './style.css';

export interface Asset {
  id: string; name: string; createdAt: number; bytes: number;
  skeuos?: MeshReport;
  design?: Design;
}
interface MeshReport {
  generation?: { grid: number; seed: number };
  triangles: number;
  degenerateTriangles: number;
  quality?: {
    components: number; boundaryEdges: number; nonManifoldEdges: number;
    windingConflicts: number; textureIssue: string | null; texturePresent: boolean;
    refinedTexture?: boolean;
    additionalView?: ExtraAngle;
    additionalViews?: ExtraAngle[];
    cleanupBlocked: string | null; removableTriangles: number;
    defects?: Defects | null;
  } | null;
}
interface Reference { path: string; name: string; url: string }
type ExtraAngle = Exclude<CameraAngle, 'front'>;
const viewNames = { front: 'Front', rear: 'Rear', positiveX: 'Side +X', negativeX: 'Side −X' };
const extraAngles: ExtraAngle[] = ['rear', 'positiveX', 'negativeX'];
interface MenuAction {
  label: string;
  run: () => void;
  disabled?: boolean;
  shortcut?: string;
  checked?: boolean;
  radio?: boolean;
}
interface Issue { title: string; help: string; detail?: string }

const extensions = ['png', 'jpg', 'jpeg', 'webp'];
const number = new Intl.NumberFormat();
const filesize = (bytes: number) => bytes < 1048576
  ? (bytes / 1024).toFixed(1) + ' KiB' : (bytes / 1048576).toFixed(2) + ' MiB';
const duration = (seconds: number) => Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');

function generationIssue(error: unknown): Issue {
  const detail = String(error);
  if (/out of (?:gpu )?memory|CUBLAS_STATUS_ALLOC_FAILED|CUDA_ERROR_OUT_OF_MEMORY/i.test(detail)) {
    return { title: 'GPU memory ran out', help: 'Close other apps using the GPU, then try Generate again.', detail };
  }
  if (/No foreground found|Model returned an empty surface|Degenerate mesh/i.test(detail)) {
    return { title: 'Could not reconstruct the subject', help: 'Try a PNG with one clear object on a transparent background.', detail };
  }
  if (/model files are missing|weights|CUDA is unavailable|could not start the generator/i.test(detail)) {
    return { title: 'The local generator could not start', help: 'Check the NVIDIA driver and run setup.ps1 from the project folder.', detail };
  }
  return { title: 'Generation failed', help: 'Check that the source image is still available, then try again.', detail };
}

function Menu({ name, actions }: { name: string; actions: MenuAction[] }) {
  const [expanded, setExpanded] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const choices = useCallback(() => Array.from(
    root.current?.querySelectorAll<HTMLButtonElement>('.menu-item:not(:disabled)') ?? []
  ), []);

  useEffect(() => {
    if (!expanded) return;
    choices()[0]?.focus();
    function closeOutside(event: PointerEvent) {
      if (event.target instanceof Node && !root.current?.contains(event.target)) setExpanded(false);
    }
    document.addEventListener('pointerdown', closeOutside);
    return () => document.removeEventListener('pointerdown', closeOutside);
  }, [expanded, choices]);

  function handleKey(event: ReactKeyEvent) {
    if (event.key === 'Escape' && expanded) {
      event.preventDefault();
      setExpanded(false);
      trigger.current?.focus();
      return;
    }
    if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    if (!expanded) { setExpanded(true); return; }
    const items = choices();
    if (!items.length) return;
    const index = items.findIndex(item => item === document.activeElement);
    const next = event.key === 'Home' ? 0 : event.key === 'End' ? items.length - 1
      : (index + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
    items[next]?.focus();
  }

  return <div className="menu" ref={root} onKeyDown={handleKey}
    onBlur={event => { if (!event.currentTarget.contains(event.relatedTarget)) setExpanded(false); }}>
    <button ref={trigger} type="button" className="menu-trigger" aria-haspopup="menu"
      disabled={actions.every(action => action.disabled)}
      aria-expanded={expanded} onClick={() => setExpanded(value => !value)}>{name}</button>
    {expanded && <div className="menu-popup" role="menu" aria-label={name}>
      {actions.map(action => <button key={action.label} type="button" className="menu-item"
        role={action.radio ? 'menuitemradio' : action.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
        aria-checked={action.checked} disabled={action.disabled} onClick={() => {
          setExpanded(false);
          trigger.current?.focus();
          action.run();
        }}>
        <span>{action.label}</span>{action.shortcut && <kbd>{action.shortcut}</kbd>}
      </button>)}
    </div>}
  </div>;
}

function LibraryItem({ asset, selected, onSelect }: { asset: Asset; selected: boolean; onSelect: () => void }) {
  const { ref, thumbnail } = useThumbnail(asset.id);
  return <button className="library-item" type="button" aria-pressed={selected} onClick={onSelect} title={asset.name}>
    <span className="library-thumbnail" ref={ref}>
      {thumbnail ? <img src={thumbnail} alt=""/> : thumbnail === null ? <span>Preview unavailable</span> : <span>Loading preview…</span>}
    </span>
    <span className="library-name">{asset.name}</span>
  </button>;
}

function CleanupPreview({ asset, removed, saving, cancel, saveCopy }: {
  asset: Asset; removed: number; saving: boolean; cancel: () => void; saveCopy: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [model, setModel] = useState<ArrayBuffer | null>(null);
  const [stats, setStats] = useState<MeshStats | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    let active = true;
    const element = dialog.current!;
    element.showModal();
    invoke<ArrayBuffer>('preview_cleanup', { id: asset.id })
      .then(bytes => { if (active) setModel(bytes); })
      .catch(reason => { if (active) setError(String(reason)); });
    return () => { active = false; element.close(); };
  }, [asset.id]);
  return <dialog className="cleanup-preview" ref={dialog} aria-labelledby="preview-title"
    onCancel={e => { e.preventDefault(); if (!saving) cancel(); }}>
    <h2 id="preview-title">Keep largest component</h2>
    <div className="viewport-stage">
      <Viewport model={model} shading="Material" wireframe={false} frameRequest={0} onStats={setStats} onError={setError}/>
      {!stats && <p className="viewport-message">{error || 'Preparing preview…'}</p>}
    </div>
    <p>{stats && number.format(stats.triangles) + ' triangles kept · '}{number.format(removed)} removed</p>
    <p className="field-hint">Check for missing details. Saving creates a copy and keeps the original.</p>
    <footer>
      <button type="button" onClick={cancel} disabled={saving}>Cancel</button>
      <button type="button" className="primary" onClick={saveCopy} disabled={!stats || saving || !!error}>
        {saving ? 'Saving…' : 'Save copy'}
      </button>
    </footer>
  </dialog>;
}

type RepairOptions = { fillHoles: boolean; splitEdges: boolean };
type RepairRequest = { before: MeshReport; options: RepairOptions };

function EdgeKey({ defects }: { defects: Defects }) {
  return <p className="edge-key">
    {defects.open.length > 0 && <span>Open</span>}
    {defects.multiple.length > 0 && <span className="multiple">Non-manifold</span>}
    {defects.winding.length > 0 && <span className="winding">Winding</span>}
    {defects.truncated && 'First 4,096 edges only'}
  </p>;
}

function RepairPreview({ asset, original, request, cancel, onSaved }: {
  asset: Asset; original: ArrayBuffer; request: RepairRequest; cancel: () => void; onSaved: (asset: Asset) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [copy, setCopy] = useState<ArrayBuffer | null>(null);
  const [after, setAfter] = useState<MeshReport>();
  const [before, setBefore] = useState(false);
  const [markers, setMarkers] = useState(true);
  const [stats, setStats] = useState<MeshStats | null>(null);
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  const q = request.before.quality!;
  const result = after?.quality;
  const edges = before ? q.defects : result?.defects;
  useEffect(() => {
    let active = true;
    const element = dialog.current!;
    element.showModal();
    const report = new Channel<MeshReport>();
    report.onmessage = value => { if (active) setAfter(value); };
    invoke<ArrayBuffer>('preview_repair', { id: asset.id, options: request.options, report })
      .then(bytes => { if (active) setCopy(bytes); })
      .catch(reason => { if (active) setError(String(reason)); });
    return () => { active = false; element.close(); };
  }, [asset.id, request]);
  async function saveRepair() {
    setSaving(true);
    try {
      onSaved(await invoke<Asset>('save_repair', { id: asset.id, options: request.options }));
    } catch (reason) { setSaving(false); setError(String(reason)); }
  }
  function compare(showOriginal: boolean) {
    if (before !== showOriginal) { setStats(null); setBefore(showOriginal); }
  }
  return <dialog className="cleanup-preview repair-preview" ref={dialog} aria-labelledby="repair-title"
    onCancel={e => { e.preventDefault(); if (!saving) cancel(); }}>
    <div className="repair-controls">
      <h2 id="repair-title">Skeuos repair</h2>
      <label><input type="checkbox" checked={markers} onChange={e => setMarkers(e.target.checked)}/> Mark edges</label>
      <button aria-pressed={before} disabled={!copy} onClick={() => compare(true)}>Before</button>
      <button aria-pressed={!before} disabled={!copy} onClick={() => compare(false)}>After</button>
    </div>
    <div className="viewport-stage">
      <Viewport model={before ? original : copy} shading="Material" wireframe={false} preserveView
        defects={markers ? edges ?? undefined : undefined} frameRequest={0} onStats={setStats} onError={setError}/>
      {!stats && !error && <p className="viewport-message">Checking repair…</p>}
      {markers && edges && <EdgeKey defects={edges}/>}
    </div>
    {error && <p role="alert">{error}</p>}
    {result && after && <>
      <table aria-label="Repair comparison">
        <thead><tr><th>Mesh</th><th>Open edges</th><th>Non-manifold</th><th>Winding</th><th>Parts</th><th>Triangles</th></tr></thead>
        <tbody>{([request.before, after]).map((r, i) => <tr key={i}>
          <th>{i ? 'After' : 'Before'}</th><td>{r.quality!.boundaryEdges}</td><td>{r.quality!.nonManifoldEdges}</td>
          <td>{r.quality!.windingConflicts}</td><td>{r.quality!.components}</td><td>{number.format(r.triangles)}</td>
        </tr>)}</tbody>
      </table>
      {q.components !== result.components && <p className="part-change" role="status">Connected parts changed from {q.components} to {result.components}. Check the separated surfaces before saving.</p>}
      <p className="field-hint">{result.boundaryEdges + result.nonManifoldEdges + result.windingConflicts > 0
        ? 'Some edge issues remain. ' : ''}Check for intentional openings and texture changes. Your original stays in the library.</p>
    </>}
    <footer>
      <button onClick={cancel} disabled={saving}>Cancel</button>
      <button className="primary" onClick={saveRepair} disabled={saving || !result || !!error || !stats || before}>
        {saving ? 'Saving…' : 'Save repaired copy'}
      </button>
    </footer>
  </dialog>;
}

interface RefinementRequest {
  surface: boolean;
  texture: boolean;
  reference: string | null;
  additional: { path: string; angle: ExtraAngle }[];
}

const restPose: Pose = { joint: 'positiveXForearm', degrees: 0, skeleton: false };

function PoseControls({ pose, change }: { pose: Pose; change: (pose: Pose) => void }) {
  const head = pose.joint === 'head';
  return <div className="repair-controls pose-controls">
    <select aria-label="Joint" value={pose.joint} onChange={e => change({ ...pose, joint: e.target.value, degrees: 0 })}>
      <option value="positiveXForearm">Elbow +X</option>
      <option value="negativeXForearm">Elbow −X</option>
      <option value="positiveXShin">Knee +X</option>
      <option value="negativeXShin">Knee −X</option>
      <option value="head">Head</option>
    </select>
    <label><input type="checkbox" checked={pose.skeleton} onChange={e => change({ ...pose, skeleton: e.target.checked })}/> Skeleton</label>
    <input type="range" aria-label="Joint rotation in degrees" min={head ? -25 : 0} max={head ? 25 : 60}
      value={pose.degrees} onChange={e => change({ ...pose, degrees: Number(e.target.value) })}/>
    <output>{pose.degrees}°</output>
    <button onClick={() => change({ ...pose, degrees: 0 })}>Reset</button>
  </div>;
}

function RefinementPreview({ asset, original, request, cancel, onSaved }: {
  asset: Asset; original: ArrayBuffer; request: RefinementRequest | 'rig';
  cancel: () => void; onSaved: (asset: Asset) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [copy, setCopy] = useState<ArrayBuffer | null>(null);
  const [before, setBefore] = useState(false);
  const [stats, setStats] = useState<MeshStats | null>(null);
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  const rig = request === 'rig';
  const [pose, setPose] = useState({ ...restPose, skeleton: true });
  const [shading, setShading] = useState<Shading>(rig || request.texture ? 'Material' : 'Clay');
  const [view, setView] = useState<{ angle: CameraAngle } | undefined>(
    rig ? { angle: 'front' } : request.additional.length ? { angle: request.additional[0].angle } : undefined);
  const [ticket] = useState(() => crypto.randomUUID());
  useEffect(() => {
    let active = true;
    const element = dialog.current!;
    element.showModal();
    invoke('refinement_session', { ticket, active: true })
      .then(() => {
        if (!active) return null;
        if (request === 'rig') return invoke<ArrayBuffer>('preview_rig', { id: asset.id, ticket });
        const { surface, texture, reference, additional } = request;
        return invoke<ArrayBuffer>('preview_refinement', { id: asset.id, ticket, options: { surface, texture }, reference, additional });
      })
      .then(bytes => { if (active) setCopy(bytes); })
      .catch(reason => { if (active) setError(String(reason)); });
    return () => {
      active = false;
      element.close();
      void invoke('refinement_session', { ticket, active: false }).catch(() => {});
    };
  }, [ticket, request, asset.id]);
  async function save() {
    setSaving(true);
    try { onSaved(await invoke<Asset>('save_refinement', { ticket })); }
    catch (reason) { setSaving(false); setError(String(reason)); }
  }
  function compare(showOriginal: boolean) {
    if (before !== showOriginal) { setStats(null); setBefore(showOriginal); }
  }
  return <dialog className="cleanup-preview repair-preview" ref={dialog} aria-labelledby="refine-title"
    onCancel={e => { e.preventDefault(); if (!saving) cancel(); }}>
    <div className="repair-controls">
      <h2 id="refine-title">{rig ? 'Character rig' : 'Skeuos refinement'}</h2>
      <select aria-label="Jump to view" value="" disabled={!stats} onChange={e => setView({ angle: e.target.value as CameraAngle })}>
        <option value="" disabled>View angle</option>
        {Object.entries(viewNames).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
      </select>
      <select value={shading} onChange={e => setShading(e.target.value as Shading)} aria-label="Preview material">
        <option>Material</option><option>Clay</option>
      </select>
      <button aria-pressed={before} disabled={!copy || saving} onClick={() => compare(true)}>Before</button>
      <button aria-pressed={!before} disabled={!copy || saving} onClick={() => compare(false)}>After</button>
    </div>
    <div className="viewport-stage">
      <Viewport model={before ? original : copy} shading={shading} wireframe={false} preserveView
        pose={rig && !before ? pose : undefined} viewRequest={view} frameRequest={0} onStats={setStats} onError={setError}/>
      {!stats && !error && <p className="viewport-message">{copy ? 'Opening model…' : rig ? 'Fitting skeleton…' : 'Refining on CPU…'}</p>}
    </div>
    {error && <p role="alert">{error}</p>}
    {rig ? <>
      {!before && stats?.joints && <PoseControls pose={pose} change={setPose}/>}
      <p className="field-hint">Check the elbows, knees and head. Poses are temporary. Saving creates a rigged copy in the rest pose.</p>
    </> : <>
    <p>{[request.surface && 'Surface smoothing', request.texture && (request.reference ? 'Front reference' : 'Embedded texture'),
      ...request.additional.map(view => viewNames[view.angle]),
      stats && number.format(stats.triangles) + ' triangles'].filter(Boolean).join(' · ')}</p>
    <p className="field-hint">{request.additional.length ? 'Check the image alignment and seams from several angles. ' :
      request.texture ? 'Rotate to inspect the sides and back. Unseen colors are estimated. ' : ''}Saving keeps the original.</p>
    </>}
    <footer>
      <button onClick={cancel} disabled={saving}>Cancel</button>
      <button className="primary" disabled={saving || !!error || before || !copy || !stats} onClick={save}>
        {saving ? 'Saving…' : rig ? 'Save rigged copy' : 'Save refined copy'}
      </button>
    </footer>
  </dialog>;
}

function ViewSlot({ angle, file, busy, choose, remove, fail }: {
  angle: ExtraAngle; file?: string; busy: boolean; choose: () => Promise<void>; remove: () => void; fail: () => void;
}) {
  const [thumbnail, setThumbnail] = useState('');
  const onFailure = useRef(fail);
  onFailure.current = fail;
  useEffect(() => {
    setThumbnail('');
    if (!file) return;
    let active = true;
    let url = '';
    invoke<ArrayBuffer>('read_reference', { path: file }).then(bytes => {
      if (!active) return;
      url = URL.createObjectURL(new Blob([bytes]));
      setThumbnail(url);
    }).catch(() => { if (active) onFailure.current(); });
    return () => { active = false; if (url) URL.revokeObjectURL(url); };
  }, [file]);
  const label = viewNames[angle];
  const action = (file ? 'Replace ' : 'Add ') + label + ' image';
  return <div className="view-slot">
    <button disabled={busy} aria-label={action} title={file || action} onClick={choose}>
      {thumbnail ? <img alt="" src={thumbnail} onError={fail}/> : <ImagePlus size={19}/>}
      <span>{label}</span>
    </button>
    {file && <button className="clear-view" aria-label={'Remove ' + label + ' image'} onClick={remove}><X size={12}/></button>}
  </div>;
}

function MeshChecks({ asset, busy, preview, repair, overlay, setOverlay, reference, refine, pickView }: {
  pickView: () => Promise<string | null>;
  asset: Asset; busy: boolean; preview: (removed: number) => void; repair: (request: RepairRequest) => void;
  overlay?: Defects; setOverlay: (value?: Defects) => void;
  reference: Reference | null; refine: (request: RefinementRequest) => void;
}) {
  const [surface, setSurface] = useState(false);
  const [texture, setTexture] = useState(true);
  const [usePath, setUsePath] = useState<string | null>(null);
  const [images, setImages] = useState<Partial<Record<ExtraAngle, string>>>({});
  const [invalid, setInvalid] = useState<Partial<Record<ExtraAngle, string>>>({});
  function setViewFile(angle: ExtraAngle, file?: string) {
    setImages(prev => ({ ...prev, [angle]: file }));
    setInvalid(prev => ({ ...prev, [angle]: undefined }));
    if (file) setTexture(true);
  }
  const [fill, setFill] = useState(true);
  const [split, setSplit] = useState(true);
  const [report, setReport] = useState(asset.skeuos);
  const [error, setError] = useState('');
  useEffect(() => {
    if (asset.skeuos?.quality?.defects) return;
    let active = true;
    invoke<MeshReport>('inspect_model', { id: asset.id })
      .then(result => { if (active) setReport(result); })
      .catch(reason => { if (active) setError(String(reason)); });
    return () => { active = false; };
  }, [asset]);
  const q = report?.quality;
  if (!report || !q) return <p className="field-hint">{error || 'Checking mesh…'}</p>;
  const options = { fillHoles: fill && q.boundaryEdges > 0, splitEdges: split && q.nonManifoldEdges > 0 };
  const path = reference && usePath === reference.path ? reference.path : null;
  const hasViews = !!(q.additionalView || q.additionalViews?.length);
  const canAdd = !q.textureIssue && (!hasViews || !!path);
  const views = canAdd ? extraAngles.flatMap(angle => {
    const file = images[angle];
    return file ? [{ angle, path: file }] : [];
  }) : [];
  const canTexture = q.texturePresent && !q.textureIssue && (!q.refinedTexture || !!path || views.length > 0);
  const withTexture = texture && canTexture;
  const files = views.map(v => v.path.toLowerCase());
  const duplicate = new Set(files).size < files.length || (!!path && files.includes(path.toLowerCase()));
  const viewError = duplicate ? 'Use a different image for each view.' : views.map(v => invalid[v.angle]).find(Boolean);
  return <>
    <section className="edit-reference">
      <h2>Skeuos refinement</h2>
      {q.texturePresent && <>
        <label><input type="checkbox" checked={texture && canTexture} disabled={!canTexture} onChange={e => setTexture(e.target.checked)}/> Refine texture</label>
        {reference && <label title={reference.name}><input type="checkbox" checked={!!path} onChange={e => {
          setUsePath(e.target.checked ? reference.path : null);
          if (e.target.checked) setTexture(true);
        }}/> Use loaded reference</label>}
        <p className="field-hint">{path ? 'Front comes from the loaded image.' : hasViews ?
          'Load the original front image to replace saved views.' : q.refinedTexture ?
          'Keep the saved front or load the original image.' : 'Using the embedded front texture.'}</p>
        {canAdd && <fieldset className="view-set">
          <legend>Extra views · {views.length} / 3</legend>
          <div className="view-slots">
            {extraAngles.map(angle => <ViewSlot key={angle} angle={angle} file={images[angle]} busy={busy}
              choose={async () => { const file = await pickView(); if (file) setViewFile(angle, file); }}
              remove={() => setViewFile(angle)}
              fail={() => setInvalid(prev => ({ ...prev, [angle]: 'Cannot open ' + viewNames[angle] + '. Replace the image.' }))}/>)}
          </div>
          <p className="field-hint">Match the pose. +X faces left, −X faces right.</p>
          {viewError && <p role="alert">{viewError}</p>}
        </fieldset>}
      </>}
      <label><input type="checkbox" checked={surface} onChange={e => setSurface(e.target.checked)}/> Smooth surface</label>
      <button className="full-width export" disabled={busy || !(surface || withTexture) || !!(withTexture && viewError)}
        onClick={() => refine({ surface, texture: withTexture, reference: withTexture ? path : null, additional: withTexture ? views : [] })}>Preview refinement</button>
    </section>
    <section className="edit-reference">
    <h2>Skeuos mesh checks</h2>
    {q.defects && q.boundaryEdges + q.nonManifoldEdges + q.windingConflicts > 0 && <>
      <label><input type="checkbox" checked={!!overlay} onChange={e => setOverlay(e.target.checked ? q.defects! : undefined)}/> Highlight edges through mesh</label>
      {overlay && <EdgeKey defects={overlay}/>}
    </>}
    <dl className="model-info mesh-checks">
      <div title="Parts connected through matching positions, including texture seams"><dt>Connected parts</dt><dd>{number.format(q.components)}</dd></div>
      <div title="Edges belonging to one triangle"><dt>Open edges</dt><dd>{number.format(q.boundaryEdges)}</dd></div>
      <div title="Edges shared by three or more triangles"><dt>Non-manifold edges</dt><dd>{number.format(q.nonManifoldEdges)}</dd></div>
      <div title="Two triangles traverse their shared edge in the same direction"><dt>Winding conflicts</dt><dd>{number.format(q.windingConflicts)}</dd></div>
      <div><dt>Zero-area faces</dt><dd>{number.format(report.degenerateTriangles)}</dd></div>
    </dl>
    <p className="field-hint">{q.textureIssue ?? (q.texturePresent ? 'Embedded texture and UVs found.' : 'No base color texture.')}</p>
    {!q.textureIssue && (q.boundaryEdges > 0 || q.nonManifoldEdges > 0) && <div className="repair-options">
      {q.boundaryEdges > 0 && <label><input type="checkbox" checked={fill} onChange={e => setFill(e.target.checked)}/> Fill small holes</label>}
      {q.nonManifoldEdges > 0 && <label><input type="checkbox" checked={split} onChange={e => setSplit(e.target.checked)}/> Separate pinched surfaces</label>}
      <button className="full-width export primary" disabled={busy || !(options.fillHoles || options.splitEdges)}
        onClick={() => repair({ before: report, options })}>Preview repair</button>
    </div>}
    {asset.design?.recipe.kind === 'assembly.v1' ? <p className="field-hint">Use Revise recipe to keep named parts. Region edits create a flat copy.</p> : <>
    <p className="field-hint">{q.cleanupBlocked ?? `Keeping the largest part removes ${number.format(q.removableTriangles)} triangles.`}</p>
    {!q.cleanupBlocked && <button type="button" className="full-width export" onClick={() => preview(q.removableTriangles)} disabled={busy}>
      Preview cleanup
    </button>}
    </>}
  </section></>;
}

function App() {
  const [history, setHistory] = useState<Asset[]>([]);
  const [historyLoaded, setHistoryLoaded] = useState(false);
  const [selected, setSelected] = useState<Asset | null>(null);
  const [loaded, setLoaded] = useState<{ id: string; bytes: ArrayBuffer } | null>(null);
  const [viewError, setViewError] = useState('');
  const [stats, setStats] = useState<MeshStats | null>(null);
  const [reference, setReference] = useState<Reference | null>(null);
  const [edited, setEdited] = useState<Reference | null>(null);
  const [useEdited, setUseEdited] = useState(false);
  const [instruction, setInstruction] = useState('');
  const [editorAvailable, setEditorAvailable] = useState<boolean | null>(null);
  const [editing, setEditing] = useState(false);
  const [stage, setStage] = useState('');
  const [elapsed, setElapsed] = useState(0);
  const [shading, setShading] = useState<Shading>('Material');
  const [cel, setCel] = useState(defaultCel);
  const modelStats = useCallback((next: MeshStats | null) => {
    setStats(next);
    setCel(next?.cel ?? defaultCel);
    if (next?.cel) {
      setShading('Cel');
      setWireframe(false);
    } else {
      setShading(previous => previous === 'Cel' ? 'Material' : previous);
    }
  }, []);
  const [wireframe, setWireframe] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [frameRequest, setFrameRequest] = useState(0);
  const [faceRequest, setFaceRequest] = useState(0);
  const [issue, setIssue] = useState<Issue | null>(null);
  const [importing, setImporting] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [cleaning, setCleaning] = useState(false);
  const [previewRemoval, setPreviewRemoval] = useState<number | null>(null);
  const [overlay, setOverlay] = useState<Defects>();
  const [repair, setRepair] = useState<RepairRequest | null>(null);
  const [assistantOpen, setAssistantOpen] = useState(false);
  const [regionOpen, setRegionOpen] = useState(false);
  const [faceOpen, setFaceOpen] = useState(false);
  const [modeling, setModeling] = useState<'new' | 'revise' | null>(null);
  const [refinement, setRefinement] = useState<RefinementRequest | 'rig' | null>(null);
  const [pose, setPose] = useState(restPose);
  const [refineTexture, setRefineTexture] = useState(true);
  const [quality, setQuality] = useState('high');
  const [seed, setSeed] = useState('42');
  const seedValid = /^\d+$/.test(seed) && Number(seed) <= 4294967295;
  const [notice, setNotice] = useState('');
  const [preferExport, setPreferExport] = useState(true);
  const locked = useRef(false);
  const loadingInput = useRef(false);
  const dialogOpen = useRef(false);
  const meshJob = useRef(false);

  useEffect(() => {
    let active = true;
    invoke<Asset[]>('list_assets').then(list => {
      if (!active) return;
      setHistory(current => [...current, ...list.filter(asset => !current.some(item => item.id === asset.id))]);
      setHistoryLoaded(true);
      if (list.length) setSelected(current => current ?? list[0]);
    }).catch(error => {
      if (active) setIssue({ title: 'Could not read the model library', help: 'Check that the app can access its local data folder.', detail: String(error) });
    });
    return () => { active = false; };
  }, []);

  useEffect(() => {
    let active = true;
    setLoaded(null);
    if (selected) {
      invoke<ArrayBuffer>('read_model', { id: selected.id })
        .then(bytes => { if (active) setLoaded({ id: selected.id, bytes }); })
        .catch(() => { if (active) setViewError('The saved GLB could not be read. Try generating this model again.'); });
    }
    return () => { active = false; };
  }, [selected]);

  useEffect(() => () => { if (reference) URL.revokeObjectURL(reference.url); }, [reference]);
  useEffect(() => () => { if (edited) URL.revokeObjectURL(edited.url); }, [edited]);
  useEffect(() => {
    invoke<boolean>('image_editor_available').then(setEditorAvailable).catch(() => setEditorAvailable(false));
  }, []);

  function discardEdit() {
    setEdited(null);
    setUseEdited(false);
  }

  function removeReference() {
    setReference(null);
    discardEdit();
    setInstruction('');
    setIssue(null);
    setNotice('');
  }

  const importImage = useCallback(async (path: string) => {
    if (locked.current || loadingInput.current) return;
    loadingInput.current = true;
    setImporting(true);
    setIssue(null);
    setNotice('');
    try {
      const bytes = await invoke<ArrayBuffer>('read_reference', { path });
      const url = URL.createObjectURL(new Blob([bytes]));
      const image = new Image();
      try { image.src = url; await image.decode(); }
      catch { URL.revokeObjectURL(url); throw new Error('The image could not be decoded.'); }
      setReference({ path, url, name: path.split(/[\\/]/).at(-1) ?? 'Reference image' });
      setEdited(null);
      setUseEdited(false);
      setInstruction('');
      setPreferExport(false);
    } catch (error) {
      setIssue({ title: 'Could not open the image', help: 'Choose a readable PNG, JPEG, or WebP under 32 MB.', detail: String(error) });
    } finally {
      loadingInput.current = false;
      setImporting(false);
    }
  }, []);

  useEffect(() => {
    let disposed = false;
    let unsubscribe: (() => void) | undefined;
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === 'over' || payload.type === 'enter') setDragging(!locked.current && !loadingInput.current && !dialogOpen.current);
      if (payload.type === 'leave' || payload.type === 'drop') setDragging(false);
      if (payload.type === 'drop' && payload.paths[0] && !dialogOpen.current) void importImage(payload.paths[0]);
    }).then(unlisten => { if (disposed) unlisten(); else unsubscribe = unlisten; })
      .catch(error => {
        if (!disposed) setIssue({ title: 'Drag and drop is unavailable', help: 'Use File → Open image to import a reference.', detail: String(error) });
      });
    return () => { disposed = true; unsubscribe?.(); };
  }, [importImage]);

  const pickImage = useCallback(async () => {
    if (locked.current || loadingInput.current || dialogOpen.current) return null;
    dialogOpen.current = true;
    try {
      return await open({ multiple: false, filters: [{ name: 'Reference images', extensions }] });
    } catch (error) {
      setIssue({ title: 'Could not open the file picker', help: 'Try dropping an image into the reference panel.', detail: String(error) });
      return null;
    } finally { dialogOpen.current = false; }
  }, []);
  const choose = useCallback(async () => {
    const path = await pickImage();
    if (path) await importImage(path);
  }, [importImage, pickImage]);

  const select = useCallback((asset: Asset) => {
    if (asset.id === selected?.id) return;
    setOverlay(undefined);
    setRepair(null);
    setRefinement(null);
    setPose(restPose);
    setFaceRequest(0);
    setRegionOpen(false);
    setFaceOpen(false);
    setStats(null);
    setViewError('');
    setSelected(asset);
    setPreferExport(true);
    setNotice('');
  }, [selected]);

  const generationReference = useEdited ? edited ?? reference : reference;

  async function editReference() {
    if (!editorAvailable || !reference || !instruction.trim() || locked.current || loadingInput.current || dialogOpen.current) return;
    locked.current = true;
    setEditing(true);
    setIssue(null);
    setNotice('');
    setStage('Starting image editor');
    setElapsed(0);
    const startedAt = performance.now();
    const timer = window.setInterval(() => setElapsed(Math.floor((performance.now() - startedAt) / 1000)), 250);
    const progress = new Channel<{ label: string }>();
    progress.onmessage = update => { if (locked.current) setStage(update.label); };
    try {
      const path = await invoke<string>('edit_reference', { source: reference.path, instruction: instruction.trim(), progress });
      const bytes = await invoke<ArrayBuffer>('read_reference', { path });
      const url = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }));
      setEdited({ path, url, name: reference.name + ' (edited)' });
      setUseEdited(true);
      setPreferExport(false);
      setNotice('Edited reference ready to review');
    } catch (error) {
      const detail = String(error);
      const issue = generationIssue(error);
      setIssue({
        title: issue.title === 'GPU memory ran out' ? issue.title : 'Could not edit the reference',
        help: issue.title === 'GPU memory ran out' ? 'Close other apps using the GPU, then try editing again.' :
          /Instruction is too long/.test(detail) ? 'Use a shorter instruction.' : 'Try a shorter edit or run setup.ps1 -ImageEditor to check the model files.',
        detail,
      });
    } finally {
      clearInterval(timer);
      locked.current = false;
      setEditing(false);
      setStage('');
    }
  }

  const generate = useCallback(async () => {
    if (!generationReference || !seedValid || locked.current || loadingInput.current || dialogOpen.current) return;
    locked.current = true;
    setIssue(null);
    setNotice('');
    setStage('Starting generator');
    setElapsed(0);
    const startedAt = performance.now();
    const timer = window.setInterval(() => setElapsed(Math.floor((performance.now() - startedAt) / 1000)), 250);
    const progress = new Channel<{ label: string }>();
    progress.onmessage = update => { if (locked.current) setStage(update.label); };
    try {
      const asset = await invoke<Asset>('generate', { source: generationReference.path, progress, refineTexture, quality, seed: Number(seed) });
      setHistory(list => [asset, ...list.filter(item => item.id !== asset.id)]);
      setShading('Material');
      setWireframe(false);
      select(asset);
      setNotice(refineTexture && !asset.skeuos?.quality?.refinedTexture ? 'Model saved with original texture · refinement unavailable' : 'Model added to library');
    } catch (error) {
      setPreferExport(false);
      setIssue(generationIssue(error));
    } finally {
      clearInterval(timer);
      locked.current = false;
      setStage('');
    }
  }, [generationReference, select, refineTexture, quality, seed, seedValid]);

  const exportGlb = useCallback(async (assembly = false) => {
    if (!selected || dialogOpen.current) return;
    dialogOpen.current = true;
    setExporting(true);
    setIssue(null);
    setNotice('');
    try {
      const destination = await save({ defaultPath: selected.name + (assembly ? '-assembly.glb' : '.glb'), filters: [{ name: 'GLB model', extensions: ['glb'] }] });
      if (destination) {
        await invoke('export_model', { id: selected.id, destination, assembly });
        setNotice('GLB exported');
      }
    } catch (error) {
      setIssue({ title: 'Could not export the GLB', help: 'Choose a writable folder and a .glb filename, then try again.', detail: String(error) });
    } finally {
      dialogOpen.current = false;
      setExporting(false);
    }
  }, [selected]);

  async function cleanModel() {
    if (!selected || !stats || locked.current || meshJob.current) return;
    meshJob.current = true;
    setCleaning(true);
    setIssue(null);
    setNotice('');
    try {
      const { asset, removedTriangles } = await invoke<{ asset: Asset; removedTriangles: number }>('clean_model', { id: selected.id });
      setHistory(list => [asset, ...list]);
      select(asset);
      setNotice('Cleaned copy saved · ' + number.format(removedTriangles) + ' triangles removed');
    } catch (error) {
      setIssue({ title: 'Could not save the cleaned copy', help: 'The original model is unchanged.', detail: String(error) });
    } finally {
      meshJob.current = false;
      setPreviewRemoval(null);
      setCleaning(false);
    }
  }

  const frameModel = useCallback(() => {
    if (stats) setFrameRequest(value => value + 1);
  }, [stats]);

  useEffect(() => {
    function shortcuts(event: KeyboardEvent) {
      if (assistantOpen || modeling || regionOpen || faceOpen || refinement || repair || previewRemoval !== null || event.repeat || event.isComposing || event.altKey || event.metaKey) return;
      if (event.target instanceof HTMLElement && (event.target.isContentEditable ||
        event.target.closest('input, textarea, select, [role="textbox"]'))) return;
      const key = event.key.toLowerCase();
      const action = event.ctrlKey ? ({
        o: choose, enter: generate, e: exportGlb,
      } as Record<string, () => void>)[key] : key === 'f' && !event.shiftKey ? frameModel : undefined;
      if (!action) return;
      event.preventDefault();
      void action();
    }
    window.addEventListener('keydown', shortcuts);
    return () => window.removeEventListener('keydown', shortcuts);
  }, [choose, generate, exportGlb, frameModel, previewRemoval, repair, refinement, regionOpen, faceOpen, modeling, assistantOpen]);

  const busy = Boolean(stage);
  const inputLocked = busy || importing;
  const canGenerate = Boolean(reference) && seedValid && !inputLocked;
  const canExport = Boolean(selected) && !exporting;
  const model = loaded?.id === selected?.id ? loaded?.bytes ?? null : null;
  const viewportMessage = viewError || (selected ? (stats ? '' : 'Opening model…') : 'Generate or select a model to inspect it here.');
  const modelPreferred = Boolean(selected && preferExport && !busy);
  const status = busy ? stage : cleaning ? 'Cleaning mesh' : issue ? issue.title : viewError ? 'Preview unavailable' : exporting ? 'Exporting GLB' :
    importing ? 'Reading reference image' : selected && !stats ? 'Opening model' : notice ||
    (reference ? 'Ready to generate' : selected ? 'Model ready' : 'Add a reference image');

  return <div className="shell">
    <nav className="top-toolbar" aria-label="Studio menus">
      <Menu name="File" actions={[
        { label: 'Open image…', shortcut: 'Ctrl+O', run: choose, disabled: inputLocked || exporting },
        { label: 'Generate', shortcut: 'Ctrl+Enter', run: generate, disabled: !canGenerate || exporting },
        { label: 'Export GLB…', shortcut: 'Ctrl+E', run: exportGlb, disabled: !canExport },
      ]}/>
      <Menu name="View" actions={[
        { label: 'Material', checked: shading === 'Material', radio: true, disabled: !stats, run: () => { setShading('Material'); setWireframe(false); } },
        { label: 'Clay', checked: shading === 'Clay', radio: true, disabled: !stats, run: () => { setShading('Clay'); setWireframe(false); } },
        { label: 'Cel', checked: shading === 'Cel', radio: true, disabled: !stats?.expressions, run: () => { setShading('Cel'); setWireframe(false); } },
        { label: 'Wireframe', checked: wireframe, disabled: !stats, run: () => setWireframe(value => !value) },
        { label: 'Frame model', shortcut: 'F', run: frameModel, disabled: !stats },
      ]}/>
      <button className="menu-trigger modeling-trigger" disabled={inputLocked || cleaning || exporting}
        onClick={() => setModeling('new')}>Model with Skeuos</button>
      <button className="menu-trigger" disabled={inputLocked || cleaning || exporting}
        onClick={() => setAssistantOpen(true)}>AI tools</button>
    </nav>
    {assistantOpen && <AssistantSetup selected={selected} reference={generationReference?.path}
      choose={pickImage} close={() => setAssistantOpen(false)}/>}
    {modeling && <Modeling selected={selected} choose={pickImage} loaded={generationReference?.path} initial={modeling === 'revise' ? selected?.design : undefined}
      close={() => setModeling(null)} saved={asset => {
        setModeling(null);
        setHistory(list => [asset, ...list]);
        select(asset);
        setNotice('Model and recipe saved');
      }}/>}

    <main className="workspace">
      <aside className="dock reference-panel" aria-labelledby="reference-title">
        <h1 className="panel-heading" id="reference-title">Reference image</h1>
        <div className="panel-body">
          {reference ? <>
            {edited ? <div className="reference-versions" role="group" aria-label="Reference used for generation">
              <div className="reference-tile">
                <button type="button" className="reference-choice" aria-pressed={!useEdited} disabled={inputLocked} onClick={() => { setUseEdited(false); setPreferExport(false); }}>
                  <img src={reference.url} alt=""/> Original
                </button>
                <button type="button" className="icon-button reference-dismiss" aria-label="Remove reference image" title="Remove reference image" disabled={inputLocked} onClick={removeReference}>
                  <X size={15} aria-hidden="true"/>
                </button>
              </div>
              <div className="reference-tile">
                <button type="button" className="reference-choice" aria-pressed={useEdited} disabled={inputLocked} onClick={() => { setUseEdited(true); setPreferExport(false); }}>
                  <img src={edited.url} alt=""/> Edited
                </button>
                <button type="button" className="icon-button reference-dismiss" aria-label="Discard edited image" title="Discard edited image" disabled={inputLocked} onClick={() => { discardEdit(); setNotice(''); }}>
                  <X size={15} aria-hidden="true"/>
                </button>
              </div>
            </div> : <div className={'reference-preview reference-tile' + (dragging ? ' dragging' : '')}>
              <img src={reference.url} alt="Selected reference"/>
              <button type="button" className="icon-button reference-dismiss" aria-label="Remove reference image" title="Remove reference image" disabled={inputLocked} onClick={removeReference}>
                <X size={15} aria-hidden="true"/>
              </button>
            </div>}
            <p className="filename" title={reference.name}>{reference.name}</p>
            <div className="reference-controls">
              <button type="button" disabled={inputLocked || exporting} onClick={choose}>Replace</button>
            </div>
          </> : <button type="button" className={'dropzone' + (dragging ? ' dragging' : '')} disabled={inputLocked || exporting} onClick={choose}>
            <ImagePlus size={20} aria-hidden="true"/>
            <span>{importing ? 'Reading image…' : 'Drop an image or browse'}</span>
            <small>PNG, JPEG, WebP</small>
          </button>}
          <p className="model-engine">Hunyuan3D Mini Turbo, runs on your GPU</p>
          <div className="generation-settings">
            <label>Mesh quality
              <select value={quality} disabled={inputLocked} onChange={e => setQuality(e.target.value)}>
                <option value="standard">Standard · 97³</option>
                <option value="high">High · 193³</option>
                <option value="ultra">Ultra · 257³</option>
              </select>
            </label>
            <label title="Keep the same seed to compare quality settings">Seed
              <input type="text" inputMode="numeric" value={seed} disabled={inputLocked}
                aria-invalid={!seedValid} onChange={e => setSeed(e.target.value)}/>
            </label>
          </div>
          {!seedValid && <p role="alert" className="seed-error">Enter a seed from 0 to 4294967295.</p>}
          {quality === 'ultra' && <p className="quality-hint">Slower. Check fine details for stray pieces.</p>}
          <label className="refine-generation"><input type="checkbox" checked={refineTexture} disabled={busy}
            onChange={e => setRefineTexture(e.target.checked)}/> Refine texture after generation</label>
          <button type="button" className={'full-width' + (modelPreferred ? '' : ' primary')}
            disabled={!canGenerate || exporting} onClick={generate}>{busy && !editing ? 'Generating…' : 'Generate'}</button>
          {!reference && <p className="field-hint">Add an image to generate</p>}
          {busy && <div className="generation-progress">
            <div className="generation-stage"><span>{stage}</span><time>{duration(elapsed)}</time></div>
            <div className="indeterminate" role="progressbar" aria-label="Generation in progress"><span/></div>
          </div>}
          {reference && <details className="edit-reference">
            <summary>Edit reference</summary>
            {editorAvailable ? <>
              <label htmlFor="edit-instruction">Instruction</label>
              <textarea id="edit-instruction" value={instruction} maxLength={280} rows={5}
                placeholder="Make the blue roof red" disabled={inputLocked} onChange={event => setInstruction(event.target.value)}/>
              <button type="button" className="full-width" disabled={inputLocked || !instruction.trim() || exporting}
                onClick={editReference}>{editing ? 'Editing…' : 'Preview edit'}</button>
            </> : <p className="field-hint">{editorAvailable === null ? 'Checking local image editor…' : 'Install the local editor with setup.ps1 -ImageEditor, then reopen Studio.'}</p>}
          </details>}
          {issue && <div className="issue" role="alert">
            <div className="issue-heading"><strong>{issue.title}</strong><button type="button" className="icon-button"
              aria-label="Dismiss error" title="Dismiss error" onClick={() => setIssue(null)}><X size={15}/></button></div>
            <p>{issue.help}</p>
            {issue.detail && <details><summary>Error details</summary><p>{issue.detail}</p></details>}
          </div>}
        </div>
      </aside>

      <section className="viewport" aria-label="Model viewport">
        <div className="viewport-toolbar">
          <h2>Viewport</h2>
          <div className="viewport-controls">
            <label className="shading-control">
              <select aria-label="Shading mode" value={shading} disabled={!stats} onChange={event => {
                setShading(event.target.value as Shading); setWireframe(false);
              }}>
                <option value="Material">Material</option><option value="Clay">Clay</option>
                {stats?.expressions && <option value="Cel">Cel</option>}
              </select><ChevronDown size={14} aria-hidden="true"/>
            </label>
            <button type="button" className="icon-button" aria-label="Wireframe" title="Wireframe" aria-pressed={wireframe} disabled={!stats} onClick={() => setWireframe(value => !value)}><Grid3X3 size={16}/></button>
            <button type="button" className="icon-button" aria-label="Frame model" title="Frame model (F)" disabled={!stats} onClick={frameModel}><Frame size={16}/></button>
          </div>
        </div>
        <div className="viewport-stage">
          <Viewport model={model} shading={shading} cel={cel} wireframe={wireframe} pose={pose} defects={overlay} frameRequest={frameRequest} faceRequest={faceRequest} onStats={modelStats} onError={setViewError}/>
          {viewportMessage && <p className={'viewport-message' + (viewError ? ' viewport-error' : '')}>{viewportMessage}</p>}
          {stats && <p className="viewport-hint">Drag to orbit · Scroll to zoom</p>}
        </div>
      </section>

      <aside className="dock model-panel" aria-labelledby="model-title">
        <h2 className="panel-heading" id="model-title">Model information</h2>
        <div className="panel-body">
          {selected ? <dl className="model-info">
            <div><dt>Name</dt><dd title={selected.name}>{selected.name}</dd></div>
            <div><dt>File size</dt><dd title={number.format(selected.bytes) + ' bytes'}>{filesize(selected.bytes)}</dd></div>
            {selected.skeuos?.generation && <div><dt>Source</dt>
              <dd>{selected.skeuos.generation.grid}³ · Seed {selected.skeuos.generation.seed}</dd>
            </div>}
            {stats && <>
              <div><dt>Triangles</dt><dd>{number.format(stats.triangles)}</dd></div>
              <div><dt>Vertices</dt><dd>{number.format(stats.vertices)}</dd></div>
            </>}
          </dl> : <p className="field-hint">No model selected.</p>}
          <button type="button" className={'full-width export' + (modelPreferred ? ' primary' : '')}
            disabled={!canExport} onClick={() => exportGlb()}><ArrowDownToLine size={15} aria-hidden="true"/> {selected?.design?.recipe.kind === 'assembly.v1' ? 'Export flat GLB' : 'Export GLB'}</button>
          {selected?.design?.recipe.kind === 'assembly.v1' && <button className="full-width export primary"
            disabled={!canExport} onClick={() => exportGlb(true)}>Export assembly GLB</button>}
          {selected && stats && (stats.joints ? <>
            <h2>Pose preview · {stats.joints} joints</h2>
            <PoseControls pose={pose} change={setPose}/>
            {stats.expressions && <>
              {shading==='Cel' && !wireframe && <>
                <h2>Cel lighting</h2>
                <CelControls value={cel} change={setCel}/>
                <p className="field-hint">Preview only. Export keeps the saved lighting.</p>
                {stats.cel && <button onClick={()=>setCel(stats.cel!)}>Restore saved lighting</button>}
              </>}
              <h2>Expressions</h2>
              <ExpressionControls pose={pose} change={setPose} speech={stats.speech} focus={() => setFaceRequest(n => n+1)}/>
            </>}
            <p className="field-hint">Export keeps the rest pose and skin weights. Use the original for mesh edits.</p>
          </> : <>
            <button className="full-width export" disabled={busy || cleaning} onClick={() => setRegionOpen(true)}>Edit region · 4 views</button>
            {selected.skeuos?.quality?.texturePresent && <button className="full-width export" disabled={busy || cleaning} onClick={() => setFaceOpen(true)}>Align facial features</button>}
            <button className="full-width export" disabled={busy || cleaning} onClick={() => setRefinement('rig')}>Preview character rig</button>
            <p className="field-hint">For upright characters facing +Z with arms angled away from the body.</p>
          </>)}
          {selected?.design && <button className="full-width export" disabled={inputLocked || cleaning || exporting}
            onClick={() => setModeling('revise')}>Revise recipe</button>}
          {selected && stats && faceOpen && <FaceAlignment id={selected.id} front={generationReference?.path} choose={pickImage}
            close={() => setFaceOpen(false)} saved={asset => {
              setHistory(list => [asset, ...list]);
              select(asset);
              setNotice('Saved a separate model · ' + asset.name);
            }}/>}
          {selected && stats && regionOpen && <RegionEditor asset={selected} front={generationReference?.path} choose={pickImage}
            close={() => setRegionOpen(false)} saved={asset => {
              setHistory(list => [asset, ...list]);
              select(asset);
              setNotice('Edited copy saved');
            }}/>}
          {selected && stats && !stats.joints && <MeshChecks key={selected.id} asset={selected} busy={cleaning || busy} preview={setPreviewRemoval}
            overlay={overlay} setOverlay={setOverlay} repair={setRepair} reference={generationReference} refine={setRefinement} pickView={pickImage}/>}
          {selected && model && refinement && <RefinementPreview asset={selected} original={model} request={refinement}
            cancel={() => setRefinement(null)} onSaved={asset => {
              setHistory(list => [asset, ...list]);
              select(asset);
              setNotice(refinement === 'rig' ? 'Rigged copy saved' : 'Refined copy saved');
            }}/>}
          {selected && model && repair && <RepairPreview asset={selected} original={model} request={repair} cancel={() => setRepair(null)}
            onSaved={asset => {
              setHistory(list => [asset, ...list]);
              select(asset);
              setNotice('Repaired copy saved');
            }}/>}
          {selected && previewRemoval !== null && <CleanupPreview asset={selected} removed={previewRemoval}
            saving={cleaning} cancel={() => setPreviewRemoval(null)} saveCopy={cleanModel}/>}
        </div>
      </aside>
    </main>

    <section className="library" aria-labelledby="library-title">
      <h2 className="library-title" id="library-title">Model library</h2>
      {history.length ? <div className="library-items">
        {history.map(asset => <LibraryItem key={asset.id} asset={asset} selected={asset.id === selected?.id} onSelect={() => select(asset)}/>)}
      </div> : <p className="library-empty">{historyLoaded ? 'Generated models appear here.' : 'Loading models…'}</p>}
    </section>

    <footer className="status-bar"><span role="status">{status}</span>{busy && <time aria-label="Elapsed time">{duration(elapsed)}</time>}</footer>
  </div>;
}

createRoot(document.getElementById('root')!).render(<App />);
