import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { Design } from './Modeling';

const names = { front: 'Front', positiveX: 'Side +X', rear: 'Rear', negativeX: 'Side −X', sheet: 'Turnaround sheet' };
type View = keyof typeof names;
type Row = { step: number; accepted: boolean; reason: string; scores: { camera: View; silhouetteIoU: number; maskChecksum: string }[] };
type Result = {
  iteration: { history: Row[]; bestStep: number; stopped?: string };
  measuredOnly: boolean; checksum: string; recipe: Design['recipe']; baseline: string[]; overlays: string[];
};
const png = (s: string) => 'data:image/png;base64,' + s;

export function IterationPanel({ ticket, checksum, images, choose, loaded, busy, pending, preview, close, canFit }: {
  ticket: string; checksum: string; images: string[]; loaded?: string; choose: () => Promise<string | null>;
  busy: boolean; pending: (message: string) => void; close: () => void; canFit: boolean;
  preview: (recipe: Design['recipe'], expected: string) => void;
}) {
  const [files, setFiles] = useState<Partial<Record<View, string>>>({});
  const [sample, setSample] = useState(false);
  const [camera, setCamera] = useState<View>('front');
  const [index, setIndex] = useState(0);
  const [original, setOriginal] = useState(false);
  const [budget, setBudget] = useState(4);
  const [target, setTarget] = useState(99);
  const [result, setResult] = useState<Result>();
  const [manual, setManual] = useState<Row>();
  const [error, setError] = useState('');
  const entries = Object.entries(files) as [View, string][];
  const report = result?.iteration;
  const views = report?.history[0].scores;
  const frames = result ? (original ? result.baseline : result.overlays) : images;
  function reset() { setIndex(0); setResult(undefined); setOriginal(false); setError(''); }
  useEffect(() => { reset(); }, [checksum]);
  async function add(path?: string) {
    const selected = path ?? await choose();
    if (!selected) return;
    reset(); setManual(undefined);
    setFiles({ ...(camera === 'sheet' || files.sheet ? {} : files), [camera]: selected });
  }
  async function run(measure: boolean) {
    reset(); pending(measure ? 'Measuring outlines…' : 'Testing revisions locally…');
    try {
      const reply = await invoke<Result>('score_iteration', {
        ticket, checksum, sample, budget: measure ? 0 : budget, target: target / 100,
        sheet: sample ? null : files.sheet ?? null,
        references: sample || files.sheet ? [] : entries.map(([camera,path]) => ({ camera, path })),
      });
      setResult(reply);
      const baseline = reply.iteration.history[0];
      if (measure) setManual(baseline);
      else if (manual && (manual.scores.length !== baseline.scores.length || manual.scores.some((s,i) =>
        s.camera !== baseline.scores[i].camera || s.maskChecksum !== baseline.scores[i].maskChecksum))) setManual(undefined);
    } catch (e) { setError(String(e)); }
    finally { pending(''); }
  }
  return <>
    <div className="region-views">
      <div className="region-canvas">
        {frames[index] && <img alt={result ? 'Silhouette comparison' : 'Current model'} src={png(frames[index])}/>}
        {busy && <span role="status">Evaluating model…</span>}
      </div>
      {views && <div className="fit-cameras">
        {views.map((v,i) => <button key={v.camera} aria-pressed={index === i} onClick={() => setIndex(i)}>{names[v.camera]}</button>)}
        {report && report.bestStep > 0 && <button onClick={() => setOriginal(!original)}>{original ? 'Show best' : 'Show start'}</button>}
      </div>}
      <p className="field-hint">{result ? <>{original || !report?.bestStep ? 'Start' : 'Best'} · <b className="region-count">Teal is missing</b> · <b className="fit-extra">Coral is extra</b></> : 'Use matching views with a plain or transparent background.'}</p>
    </div>
    <div className="region-settings">
      <fieldset disabled={busy}>
        <h2>Reference fitting</h2>
        <label className="fit-demo"><input type="checkbox" checked={sample} onChange={e => { reset(); setManual(undefined); setSample(e.target.checked); }}/> Use sample block outlines</label>
        {sample ? <small>Front 2:1 · Side 1:1. Try the Box preset. Height stays fixed.</small> : <>
          <div className="mesh-tools">
            <select aria-label="Reference camera" value={camera} onChange={e => setCamera(e.target.value as View)}>
              {Object.entries(names).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
            </select>
            <button onClick={() => void add()}>Choose image…</button>
          </div>
          {loaded && <button onClick={() => void add(loaded)}>Use loaded image</button>}
          {entries.map(([key, path]) => <div key={key} className="ai-file"><strong>{names[key]}</strong>
            <span title={path}>{path.split(/[\\/]/).pop()}</span>
            <button onClick={() => { const f = { ...files }; delete f[key]; reset(); setManual(undefined); setFiles(f); }}>Remove</button>
          </div>)}
          {camera === 'sheet' && <small>Front, left-facing profile and rear in one row. A sheet replaces individual views.</small>}
        </>}
        <div className="mesh-tools">
          <label>Step limit<select value={budget} onChange={e => { reset(); setBudget(+e.target.value); }}>
            {[1,2,3,4,5,6,7,8].map(n => <option key={n}>{n}</option>)}
          </select></label>
          <label>Target per view<select value={target} onChange={e => { reset(); setTarget(+e.target.value); }}>
            {[85,90,95,98,99,100].map(n => <option key={n} value={n}>{n}%</option>)}
          </select></label>
        </div>
        <div className="mesh-tools">
          <button disabled={!sample && !entries.length} onClick={() => void run(true)}>Measure only</button>
          <button className="primary" disabled={!canFit || (!sample && !entries.length)} onClick={() => void run(false)}>Run local fit</button>
        </div>
        {!canFit && <small>Measure this model or use MCP for custom revisions. Local fitting supports profiles, boxes and cylinders.</small>}
        {report && <>
          <strong>{result?.measuredOnly ? 'Manual score kept for the next fit' : report.stopped}</strong>
          <table className="fit-history"><thead><tr><th>Step</th>{views?.map(v => <th key={v.camera}>{names[v.camera]}</th>)}</tr></thead>
            <tbody>
              {manual && !result?.measuredOnly && <tr><td>Manual</td>{manual.scores.map(v => <td key={v.camera}>{(v.silhouetteIoU*100).toFixed(1)}%</td>)}</tr>}
              {report.history.map(r => <tr key={r.step} title={r.reason} className={!r.accepted ? 'fit-extra' : r.step === report.bestStep ? 'region-count' : ''}>
              <td>{r.step || 'Start'}{r.step === report.bestStep && !result?.measuredOnly ? ' ✓' : ''}</td>
              {r.scores.map(v => <td key={v.camera}>{(v.silhouetteIoU*100).toFixed(1)}%</td>)}
            </tr>)}</tbody>
          </table>
          {result && report.bestStep > 0 && <button className="primary" onClick={() => preview(result.recipe,result.checksum)}>Preview best step · {report.bestStep}</button>}
        </>}
        {error && <p role="alert">{error}</p>}
        <small>Scores measure outline overlap. Check scale, depth and materials separately. No files are uploaded or saved.</small>
        <button onClick={close}>Review current model</button>
      </fieldset>
    </div>
  </>;
}
