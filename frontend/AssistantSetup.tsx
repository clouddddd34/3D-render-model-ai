import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Copy, X } from 'lucide-react';
import type { Asset } from './main';

const labels = { front: 'Front', 'positive-x': 'Facing left (+X)', rear: 'Rear', 'negative-x': 'Facing right (−X)', sheet: 'Turnaround sheet' };
type Slot = keyof typeof labels;
type Paths = { command: string; model: string | null };

export function AssistantSetup({ selected, reference, choose, close }: {
  selected: Asset | null; reference?: string; choose: () => Promise<string | null>; close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const text = useRef<HTMLTextAreaElement>(null);
  const [paths, setPaths] = useState<Paths>();
  const [limit, setLimit] = useState(4);
  const [include, setInclude] = useState(false);
  const [slot, setSlot] = useState<Slot>('front');
  const [files, setFiles] = useState<Partial<Record<Slot, string>>>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    const node = dialog.current!;
    node.showModal();
    invoke<Paths>('assistant_paths', { id: selected?.id ?? null }).then(setPaths).catch(e => setError(String(e)));
    return () => node.close();
  }, [selected?.id]);
  const entries = Object.entries(files) as [Slot, string][];
  const args = ['mcp', ...(include && paths?.model ? [paths.model] : []),
    ...(entries.length ? ['--max-steps', String(limit)] : []),
    ...entries.flatMap(([key,path]) => ['--share-' + key, path])];
  const config = paths ? JSON.stringify({ command: paths.command, args }, null, 2) : '';
  const conflict = slot === 'sheet' ? entries.some(([key]) => key !== 'sheet') : !!files.sheet;
  async function add(loaded?: string) {
    setError(''); setBusy(true); setCopied(false);
    try {
      const path = loaded ?? await choose();
      if (!path) return;
      await invoke('check_shared_image', { path, sheet: slot === 'sheet' });
      setFiles(prev => ({ ...prev, [slot]: path }));
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  }
  async function copy() {
    try { await navigator.clipboard.writeText(config); setCopied(true); }
    catch { text.current?.select(); setError('Press Ctrl+C to copy the selected settings.'); }
  }
  return <dialog className="cleanup-preview ai-setup" ref={dialog} aria-labelledby="ai-title"
    onCancel={e => { e.preventDefault(); close(); }}>
    <header className="repair-controls">
      <h2 id="ai-title">Skeuos AI tools</h2>
      <button aria-label="Close" onClick={close}><X size={14}/></button>
    </header>
    <p>Use an MCP assistant to design a model from a prompt or references. Paste the returned recipe into Model with Skeuos → Recipe JSON to preview it before saving.</p>
    <div className="ai-options">
      <select aria-label="Reference view" disabled={busy} value={slot} onChange={e => setSlot(e.target.value as Slot)}>
        {Object.entries(labels).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
      </select>
      <button disabled={!paths || busy || conflict} onClick={() => add()}>Choose image…</button>
      {reference && <button disabled={!paths || busy || conflict} onClick={() => add(reference)}>Use loaded image</button>}
    </div>
    <small>{conflict ? 'Remove existing images to switch between individual views and a sheet.' :
      slot === 'sheet' ? 'Use one row with front, left-facing profile and rear on a plain background.' :
      'Add one image per view. A transparent cutout gives the clearest outline.'}</small>
    {entries.map(([key,path]) => <div className="ai-file" key={key}>
      <strong>{labels[key]}</strong><span title={path}>{path.split(/[\\/]/).pop()}</span>
      <button aria-label={'Remove ' + labels[key]} disabled={busy} onClick={() => {
        const next = { ...files }; delete next[key]; setFiles(next); setCopied(false); setError('');
      }}><X size={13}/></button>
    </div>)}
    {selected && <label><input type="checkbox" checked={include} onChange={e => { setInclude(e.target.checked); setCopied(false); }}/>
      Include model views and measurements · {selected.name}</label>}
    {entries.length > 0 && <label>Iteration step limit <select value={limit} onChange={e => { setLimit(+e.target.value); setCopied(false); }}>
      {[1,2,3,4,5,6,7,8].map(n => <option key={n}>{n}</option>)}
    </select></label>}
    <h2>Local MCP server settings</h2>
    <p className="field-hint">Use the command and arguments in your assistant’s stdio server settings. Restart that server after changing files. Studio does not connect or upload anything here.</p>
    <textarea ref={text} readOnly aria-label="MCP command and arguments" value={config} onFocus={e => e.target.select()}/>
    <p className="ai-warning">Keep local file paths private. A connected cloud assistant may send shared images, renders and measurements to its provider.</p>
    {entries.length > 0 && <p>Try “Use view_references, {include ? 'start from GLB revision 0' : 'make a draft using design_assembly'}, then call start_iteration with a plan and a budget of {limit}. Inspect overlays after each iteration_step. Stop when nextStep is null. Return the retained recipe and checksum for Studio.”</p>}
    {!entries.length && <p>{include
      ? 'Try “Inspect the selected mesh and review its views. Suggest a small edit and return the previewed recipe.”'
      : 'Try “Use design_assembly to build a 60 mm wide phone stand. Review the views and return the full recipe JSON for Studio.”'}</p>}
    {(error || busy) && <p role="status">{busy ? 'Checking image locally…' : error}</p>}
    <footer>
      <button onClick={close}>Done</button>
      <button className="primary" disabled={!config || busy} onClick={copy}><Copy size={13}/> {copied ? 'Copied' : 'Copy settings'}</button>
    </footer>
  </dialog>;
}
