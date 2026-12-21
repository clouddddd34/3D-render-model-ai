import { useCallback, useEffect, useRef, useState, type KeyboardEvent as ReactKeyEvent } from 'react';
import { createRoot } from 'react-dom/client';
import { Channel, invoke } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import { ArrowDownToLine, ChevronDown, Frame, Grid3X3, ImagePlus, X } from 'lucide-react';
import { Viewport, type MeshStats, type Shading } from './Viewport';
import { useThumbnail } from './thumbnails';
import './style.css';

interface Asset { id: string; name: string; createdAt: number; bytes: number }
interface Reference { path: string; name: string; url: string }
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
  const [wireframe, setWireframe] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [frameRequest, setFrameRequest] = useState(0);
  const [issue, setIssue] = useState<Issue | null>(null);
  const [importing, setImporting] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [cleaning, setCleaning] = useState(false);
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

  const choose = useCallback(async () => {
    if (locked.current || loadingInput.current || dialogOpen.current) return;
    dialogOpen.current = true;
    try {
      const path = await open({ multiple: false, filters: [{ name: 'Reference images', extensions }] });
      if (path) await importImage(path);
    } catch (error) {
      setIssue({ title: 'Could not open the file picker', help: 'Try dropping an image into the reference panel.', detail: String(error) });
    } finally { dialogOpen.current = false; }
  }, [importImage]);

  const select = useCallback((asset: Asset) => {
    if (asset.id === selected?.id) return;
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
    if (!generationReference || locked.current || loadingInput.current || dialogOpen.current) return;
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
      const asset = await invoke<Asset>('generate', { source: generationReference.path, progress });
      setHistory(list => [asset, ...list.filter(item => item.id !== asset.id)]);
      setShading('Material');
      setWireframe(false);
      select(asset);
      setNotice('Model added to library');
    } catch (error) {
      setPreferExport(false);
      setIssue(generationIssue(error));
    } finally {
      clearInterval(timer);
      locked.current = false;
      setStage('');
    }
  }, [generationReference, select]);

  const exportGlb = useCallback(async () => {
    if (!selected || dialogOpen.current) return;
    dialogOpen.current = true;
    setExporting(true);
    setIssue(null);
    setNotice('');
    try {
      const destination = await save({ defaultPath: selected.name + '.glb', filters: [{ name: 'GLB model', extensions: ['glb'] }] });
      if (destination) {
        await invoke('export_model', { id: selected.id, destination });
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
      const detail = String(error);
      if (detail === 'This model is already one connected component.') setNotice(detail);
      else setIssue({ title: 'Could not clean the mesh', help: 'Select a model generated by Studio and try again.', detail });
    } finally {
      meshJob.current = false;
      setCleaning(false);
    }
  }

  const frameModel = useCallback(() => {
    if (stats) setFrameRequest(value => value + 1);
  }, [stats]);

  useEffect(() => {
    function shortcuts(event: KeyboardEvent) {
      if (event.repeat || event.isComposing || event.altKey || event.metaKey) return;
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
  }, [choose, generate, exportGlb, frameModel]);

  const busy = Boolean(stage);
  const inputLocked = busy || importing;
  const canGenerate = Boolean(reference) && !inputLocked;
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
        { label: 'Wireframe', checked: wireframe, disabled: !stats, run: () => setWireframe(value => !value) },
        { label: 'Frame model', shortcut: 'F', run: frameModel, disabled: !stats },
      ]}/>
    </nav>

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
              <textarea id="edit-instruction" value={instruction} maxLength={280} rows={2}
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
              </select><ChevronDown size={14} aria-hidden="true"/>
            </label>
            <button type="button" className="icon-button" aria-label="Wireframe" title="Wireframe" aria-pressed={wireframe} disabled={!stats} onClick={() => setWireframe(value => !value)}><Grid3X3 size={16}/></button>
            <button type="button" className="icon-button" aria-label="Frame model" title="Frame model (F)" disabled={!stats} onClick={frameModel}><Frame size={16}/></button>
          </div>
        </div>
        <div className="viewport-stage">
          <Viewport model={model} shading={shading} wireframe={wireframe} frameRequest={frameRequest} onStats={setStats} onError={setViewError}/>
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
            {stats && <>
              <div><dt>Triangles</dt><dd>{number.format(stats.triangles)}</dd></div>
              <div><dt>Vertices</dt><dd>{number.format(stats.vertices)}</dd></div>
            </>}
          </dl> : <p className="field-hint">No model selected.</p>}
          <button type="button" className={'full-width export' + (modelPreferred ? ' primary' : '')}
            disabled={!canExport} onClick={exportGlb}><ArrowDownToLine size={15} aria-hidden="true"/> Export GLB</button>
          {stats && <section className="edit-reference">
            <h2>Mesh cleanup</h2>
            <p className="field-hint">Save a copy with just the largest connected part.</p>
            <button type="button" className="full-width export" onClick={cleanModel} disabled={cleaning || busy}>
              {cleaning ? 'Cleaning mesh…' : 'Keep largest component'}
            </button>
          </section>}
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
