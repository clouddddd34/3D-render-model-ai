import { useCallback, useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { Channel, invoke } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { open, save } from '@tauri-apps/plugin-dialog';
import { Aperture, ArrowDownToLine, Box, Check, ChevronDown, CircleAlert, Crosshair, Cpu, ImagePlus, Layers3, LoaderCircle, Mouse, Sparkles, X } from 'lucide-react';
import { Viewport, type ViewMode } from './Viewport';
import './style.css';

interface Asset { id: string; name: string; createdAt: number; bytes: number }
interface Progress { label: string; percent: number }
interface Reference { path: string; name: string; url: string }

const extensions = ['png', 'jpg', 'jpeg', 'webp'];
const modes: ViewMode[] = ['Material', 'Clay', 'Wireframe'];
const detail = (error: unknown) => String(error instanceof Error ? error.message : error);
const size = (bytes: number) => (bytes / 1048576).toFixed(1) + ' MB';

function App() {
  const [history, setHistory] = useState<Asset[]>([]);
  const [selected, setSelected] = useState<Asset | null>(null);
  const [model, setModel] = useState<ArrayBuffer | null>(null);
  const [viewPending, setViewPending] = useState(false);
  const [reference, setReference] = useState<Reference | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [mode, setMode] = useState<ViewMode>('Material');
  const [dragging, setDragging] = useState(false);
  const [reset, setReset] = useState(0);
  const [error, setError] = useState('');
  const [importing, setImporting] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [notice, setNotice] = useState('');
  const locked = useRef(false);
  const loadingInput = useRef(false);

  useEffect(() => {
    let active = true;
    invoke<Asset[]>('list_assets').then(list => {
      if (!active) return;
      setHistory(list);
      if (list.length) setSelected(current => current ?? list[0]);
    }).catch(e => { if (active) setError(detail(e)); });
    return () => { active = false; };
  }, []);

  useEffect(() => {
    let active = true;
    setModel(null);
    setViewPending(Boolean(selected));
    if (selected) {
      invoke<ArrayBuffer>('read_model', { id: selected.id }).then(bytes => {
        if (active) setModel(bytes);
      }).catch(e => { if (active) setError(detail(e)); })
        .finally(() => { if (active) setViewPending(false); });
    }
    return () => { active = false; };
  }, [selected]);

  useEffect(() => () => { if (reference) URL.revokeObjectURL(reference.url); }, [reference]);

  const importImage = useCallback(async (path: string) => {
    if (locked.current || loadingInput.current) return;
    loadingInput.current = true;
    setImporting(true);
    setError('');
    setNotice('');
    try {
      const bytes = await invoke<ArrayBuffer>('read_reference', { path });
      const url = URL.createObjectURL(new Blob([bytes]));
      const image = new Image();
      try { image.src = url; await image.decode(); }
      catch { URL.revokeObjectURL(url); throw new Error('This image could not be decoded.'); }
      setReference({ path, url, name: path.split(/[\\/]/).at(-1) ?? 'Reference image' });
    } catch (e) { setError(detail(e)); }
    finally { loadingInput.current = false; setImporting(false); }
  }, []);

  useEffect(() => {
    let disposed = false;
    let unsubscribe: (() => void) | undefined;
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === 'over' || payload.type === 'enter') setDragging(!locked.current && !loadingInput.current);
      if (payload.type === 'leave' || payload.type === 'drop') setDragging(false);
      if (payload.type === 'drop' && payload.paths[0]) void importImage(payload.paths[0]);
    }).then(unlisten => { if (disposed) unlisten(); else unsubscribe = unlisten; })
      .catch(e => { if (!disposed) setError(detail(e)); });
    return () => { disposed = true; unsubscribe?.(); };
  }, [importImage]);

  async function choose() {
    try {
      const path = await open({ multiple: false, filters: [{ name: 'Reference images', extensions }] });
      if (path) await importImage(path);
    } catch (e) { setError(detail(e)); }
  }

  async function generate() {
    if (!reference || locked.current || loadingInput.current) return;
    locked.current = true;
    setError('');
    setNotice('');
    setProgress({ label: 'Starting generator', percent: 3 });
    const channel = new Channel<Progress>();
    channel.onmessage = setProgress;
    try {
      const asset = await invoke<Asset>('generate', { source: reference.path, progress: channel });
      setHistory(list => [asset, ...list.filter(item => item.id !== asset.id)]);
      setMode('Material');
      setSelected(asset);
      setNotice('Model saved to your library');
    } catch (e) { setError(detail(e)); }
    finally { locked.current = false; setProgress(null); }
  }

  async function exportGlb() {
    if (!selected || exporting) return;
    setExporting(true);
    setError('');
    setNotice('');
    try {
      const destination = await save({ defaultPath: selected.name + '.glb', filters: [{ name: 'GLB model', extensions: ['glb'] }] });
      if (destination) {
        await invoke('export_model', { id: selected.id, destination });
        setNotice('GLB exported');
      }
    } catch (e) { setError(detail(e)); }
    finally { setExporting(false); }
  }

  const busy = Boolean(progress);
  return <div className="shell">
    <header className="topbar">
      <div className="brand"><span className="logo"><Box size={19} strokeWidth={2.3}/></span><span>Creator<span className="accent">3D</span></span><span className="brand-divider"/><span className="studio">STUDIO</span></div>
      <div className="local"><span/> Local workspace</div>
    </header>
    <main className="layout">
      <aside className="panel">
        <div className="panel-intro"><div className="eyebrow"><Aperture size={15}/> GENERATE</div><h1>Image to 3D</h1><p>Turn a reference image into a textured 3D model on this PC.</p></div>
        <section className="input-section">
          <div className="section-title"><h2>Reference image</h2>{reference && <button className="icon-button" type="button" aria-label="Remove reference" title="Remove reference" disabled={busy || importing} onClick={() => setReference(null)}><X size={15}/></button>}</div>
          <button type="button" className={'dropzone ' + (dragging ? 'dragging' : '')} onClick={choose} disabled={busy || importing}>
            {reference
              ? <><img src={reference.url} alt="Selected reference"/><span className="replace"><ImagePlus size={15}/> Replace image</span></>
              : <><span className="drop-icon"><ImagePlus size={23}/></span><strong>{importing ? 'Reading image…' : 'Drop an image here'}</strong><span>or click to browse</span><small>PNG, JPG, WEBP</small></>}
          </button>
          {reference && <p className="filename" title={reference.name}>{reference.name}</p>}
        </section>
        <div className="engine"><span className="engine-icon"><Cpu size={18}/></span><div><strong>Hunyuan3D Mini Turbo</strong><span>Local CUDA model</span></div></div>
        <button className="primary" type="button" disabled={!reference || busy || importing} onClick={generate}>{busy ? <LoaderCircle className="spin" size={18}/> : <Sparkles size={18}/>} {busy ? 'Generating…' : 'Generate 3D model'}</button>
        {progress && <div className="progress" role="status"><div><span>{progress.label}</span><span>{progress.percent}%</span></div><progress value={progress.percent} max={100}/></div>}
        {error && <div className="error" role="alert"><CircleAlert size={17}/><span>{error}</span><button className="icon-button" aria-label="Dismiss error" onClick={() => setError('')}><X size={14}/></button></div>}
        <section className="library">
          <div className="section-title"><h2><Layers3 size={16}/> Model library</h2><span className="count">{history.length}</span></div>
          {history.length === 0 && <p>Generated models appear here.</p>}
          {history.map(asset => <button key={asset.id} type="button" className={'asset ' + (asset.id === selected?.id ? 'active' : '')} aria-pressed={asset.id === selected?.id} onClick={() => { setError(''); setNotice(''); setSelected(asset); }}>
            <span className="asset-icon"><Box size={17}/></span><span><strong>{asset.name}</strong><small>GLB · {size(asset.bytes)}</small></span>
          </button>)}
        </section>
      </aside>
      <section className="workbench" aria-label="Model workspace">
        <div className="workbench-header"><span><Box size={17}/> Viewport</span><div className="view-actions">
          <div className="view-mode"><select aria-label="Viewport mode" value={mode} onChange={event => setMode(event.target.value as ViewMode)}>{modes.map(value => <option key={value}>{value}</option>)}</select><ChevronDown size={13}/></div>
          <button className="icon-button" type="button" aria-label="Reset view" title="Reset view" onClick={() => setReset(value => value + 1)}><Crosshair size={17}/></button>
        </div></div>
        <div className="stage">
          <Viewport model={model} mode={mode} reset={reset} onError={setError}/>
          <div className="stage-label">{viewPending ? 'LOADING MODEL' : selected ? (model ? 'GENERATED MODEL' : 'PREVIEW UNAVAILABLE') : 'VIEWPORT SAMPLE'}</div>
          {viewPending && <div className="loading"><LoaderCircle className="spin" size={22}/></div>}
          <div className="stage-hint"><Mouse size={14}/> Drag to orbit <span>·</span> Scroll to zoom</div>
        </div>
        <footer className="workbench-footer"><div className="model-name"><strong>{selected?.name ?? '3D preview'}</strong><span>{selected ? 'GLB · ' + size(selected.bytes) : 'Generated models open here'}</span></div>
          {notice && <span className="notice" role="status"><Check size={15}/>{notice}</span>}
          <button className="secondary" type="button" disabled={!selected || exporting} onClick={exportGlb}><ArrowDownToLine size={17}/> Export GLB</button>
        </footer>
      </section>
    </main>
  </div>;
}
createRoot(document.getElementById('root')!).render(<App />);
