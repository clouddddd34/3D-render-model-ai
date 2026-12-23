import { useEffect, useRef, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type { Asset } from './main';
import type { Cel } from './cel';
import { Viewport, type MeshStats, type Shading } from './Viewport';

export interface Hair {
  color: number[];
  highlight: number[];
  shine: number;
  volume: number;
  length: number;
  sweep: number;
  flare: number;
  bangs: number[];
}
const mist: Hair = {
  color:[92,111,114], highlight:[235,220,194], shine:0.68, volume:0.55,
  length:0.72, sweep:0.28, flare:0.4, bangs:[0.72,0.44,0.24,0.74,0.38,0.46,0.78],
};
const plum: Hair = {
  color:[91,47,76], highlight:[253,161,157], shine:0.73, volume:0.38,
  length:0.34, sweep:-0.66, flare:0.73, bangs:[0.65,0.27,0.48,0.65,0.54,0.38,0.68],
};
const controls = [
  ['length','Length'], ['volume','Volume'], ['sweep','Fringe sweep'],
  ['flare','Tip flare'], ['shine','Shine'],
] as const;
const hex = (rgb:number[]) => '#' + rgb.map(n=>n.toString(16).padStart(2,'0')).join('');

export function HairEditor({asset,original,initial,cel,cancel,saved}: {
  asset: Asset; original: ArrayBuffer; initial?: Hair; cel?: Cel;
  cancel: () => void; saved: (asset: Asset) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [style,setStyle] = useState(initial ?? mist);
  const [copy,setCopy] = useState<ArrayBuffer>();
  const [stats,setStats] = useState<MeshStats|null>(null);
  const [error,setError] = useState('');
  const [before,setBefore] = useState(false);
  const [dirty,setDirty] = useState(true);
  const [busy,setBusy] = useState('');
  const [page,setPage] = useState<'shape'|'tips'>('shape');
  const [shade,setShade] = useState<Shading>(cel ? 'Cel' : 'Material');
  const [degrees,setDegrees] = useState(0);
  const [brows,setBrows] = useState(0);
  const [focus,setFocus] = useState(1);
  const current = useRef('');
  function expire() {
    const ticket = current.current;
    current.current = '';
    if (ticket) void invoke('refinement_session',{ticket,active:false}).catch(()=>{});
  }
  useEffect(()=>{
    const el = dialog.current!;
    el.showModal();
    return ()=>{ expire(); el.close(); };
  },[]);
  function edit(next: Hair) {
    if (!dirty) expire();
    setDirty(true); setStyle(next); setError('');
  }
  async function preview() {
    expire();
    setBusy('Fitting the scalp and building locks…'); setError('');
    const ticket = crypto.randomUUID();
    current.current = ticket;
    try {
      await invoke('refinement_session',{ticket,active:true});
      if (current.current !== ticket) return;
      const bytes = await invoke<ArrayBuffer>('preview_hair',{id:asset.id,style,ticket});
      if (current.current===ticket) {
        setStats(null); setCopy(bytes); setDirty(false); setBefore(false);
      }
    } catch (e) { setError(String(e)); }
    finally { setBusy(''); }
  }
  async function save() {
    setBusy('Saving a separate rig…');
    try { saved(await invoke<Asset>('save_refinement',{ticket:current.current})); }
    catch (e) { setBusy(''); setError(String(e)); setDirty(true); }
  }
  function slider(label:string, value:number, min:number, change:(n:number)=>void) {
    return <label key={label}>
      <span>{label}<output>{Math.round(value*100)}%</output></span>
      <input aria-label={label} type="range" min={min} max={100} value={Math.round(value*100)}
        disabled={!!busy} onChange={e=>change(+e.target.value/100)}/>
    </label>;
  }
  return <dialog className="cleanup-preview face-dialog hair-dialog" ref={dialog} aria-labelledby="hair-title"
    onCancel={e=>{e.preventDefault();if (!busy) cancel();}}>
    <div className="repair-controls">
      <h2 id="hair-title">Hairstyle</h2>
      <select aria-label="Hair shading" value={shade} onChange={e=>setShade(e.target.value as Shading)}>
        <option>Material</option><option>Cel</option><option>Clay</option>
      </select>
      <button onClick={()=>{setDegrees(0);setFocus(n=>n+1);}}>Frame head</button>
      <button disabled={!copy || !!busy} aria-pressed={before} onClick={()=>setBefore(true)}>Original</button>
      <button disabled={!copy || !!busy} aria-pressed={!!copy && !before} onClick={()=>setBefore(false)}>Preview</button>
    </div>
    <div className="expression-layout">
      <div className="viewport-stage">
        <Viewport model={before || !copy ? original : copy} shading={shade} cel={cel} frameHair wireframe={false}
          pose={{joint:'head',degrees,skeleton:false,weights:{browRaise:brows}}}
          frameRequest={0} faceRequest={focus} onStats={setStats} onError={setError}/>
      </div>
      <div className="sculpt-options head-options">
        <div className="face-tools">
          <button aria-pressed={page==='shape'} onClick={()=>setPage('shape')}>Cut &amp; color</button>
          <button aria-pressed={page==='tips'} onClick={()=>setPage('tips')}>Bangs</button>
        </div>
        {page==='shape' ? <>
          <div className="face-tools">
            <button disabled={!!busy} onClick={()=>edit(mist)}>Mist</button>
            <button disabled={!!busy} onClick={()=>edit(plum)}>Plum</button>
          </div>
          <div className="hair-colors">
            {(['color','highlight'] as const).map(key=><label key={key}>{key==='color'?'Base color':'Highlight'}
              <input type="color" value={hex(style[key])} disabled={!!busy} onChange={e=>{
                const rgb = e.target.value;
                edit({...style,[key]:[1,3,5].map(i=>parseInt(rgb.slice(i,i+2),16))});
              }}/>
            </label>)}
          </div>
          {controls.map(([key,label])=>slider(label,style[key],key==='sweep'?-100:0,n=>edit({...style,[key]:n})))}
        </> : <>
          <small>Left to right in the front view. Higher values extend the tip toward the eye.</small>
          {style.bangs.map((value,i)=>slider('Lock '+(i+1),value,0,n=>
            edit({...style,bangs:style.bangs.map((old,j)=>i===j?n:old)})))}
        </>}
        <button disabled={!!busy} onClick={()=>edit(initial ?? mist)}>Reset hairstyle</button>
      </div>
    </div>
    <div className="face-tools">
      <label htmlFor="hair-turn">Turn head · {degrees}°</label>
      <input id="hair-turn" type="range" min={-40} max={40} value={degrees} onChange={e=>setDegrees(+e.target.value)}/>
      <label htmlFor="hair-brows">Raise brows</label>
      <input id="hair-brows" type="range" min={0} max={100} value={Math.round(brows*100)} onChange={e=>setBrows(+e.target.value/100)}/>
    </div>
    <footer>
      <div aria-live="polite">{error ? <p role="alert">{error}</p> : busy || (dirty ? 'Choose Update preview to apply your changes.' :
        before ? 'Showing the original. Select Preview to save.' : 'Check the fringe and neckline. Shading and pose are temporary.')}</div>
      <button onClick={cancel} disabled={!!busy}>Cancel</button>
      <button onClick={preview} disabled={!!busy || (!dirty && !error)}>Update preview</button>
      <button className="primary" onClick={save} disabled={dirty || !!busy || before || !stats?.hair || !!error}>Save hair copy</button>
    </footer>
  </dialog>;
}
