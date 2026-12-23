import { useEffect, useRef, useState, type MouseEvent } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { Asset } from './main';
import { Viewport, type Pose, type MeshStats } from './Viewport';
import { celRanges, defaultCel, type Cel } from './cel';

export function CelControls({ value, change, disabled }: { value: Cel; change: (v: Cel) => void; disabled?: boolean }) {
  return <div className="sculpt-options cel-controls">
    {celRanges.map(([key, label, min, max, step, unit]) => <label key={key}>
      <span>{label}<output>{value[key]}{unit}</output></span>
      <input type="range" min={min} max={max} step={step} value={value[key]} disabled={disabled}
        aria-label={label} onChange={e=>change({...value,[key]:+e.target.value})}/>
    </label>)}
    <button disabled={disabled} onClick={()=>change(defaultCel)}>Reset lighting</button>
  </div>;
}

const channels = {
  blinkLeft: 'Blink · screen left', blinkRight: 'Blink · screen right',
  browRaise: 'Raise brows', smile: 'Smile', jawOpen: 'Open jaw',
};
const neutral: Pose = { joint: 'head', degrees: 0, skeleton: false };

export function ExpressionControls({ pose, change, focus, speech }: {
  pose: Pose; change: (next: Pose) => void; focus: () => void; speech?: boolean;
}) {
  const [linked,setLinked] = useState(true);
  const [page,setPage] = useState<'face'|'gaze'>('face');
  const gaze = (side: 'left'|'right', horizontal: boolean) => {
    const pair = (eye: string) => horizontal ? [eye+'LookLeft', eye+'LookRight'] : [eye+'LookDown', eye+'LookUp'];
    const [low,high] = pair(side);
    const value = Math.round(((pose.weights?.[high] ?? 0) - (pose.weights?.[low] ?? 0)) * 100);
    const label = (linked ? 'Both eyes' : 'Screen '+side) + (horizontal ? ' · horizontal' : ' · vertical');
    return <label><span>{label}<output>{value}</output></span>
      <input type="range" min={-100} max={100} value={value} aria-label={label} onChange={e => {
        const weights = { ...pose.weights };
        for (const eye of linked ? ['left','right'] : [side]) {
          const [a,b] = pair(eye);
          weights[a] = Math.max(0,-Number(e.target.value)/100);
          weights[b] = Math.max(0,Number(e.target.value)/100);
        }
        change({ ...pose, weights });
      }}/>
    </label>;
  };
  return <div className="sculpt-options expression-controls">
    {speech && <div className="face-tools">
      <button aria-pressed={page==='face'} onClick={()=>setPage('face')}>Face</button>
      <button aria-pressed={page==='gaze'} onClick={()=>setPage('gaze')}>Gaze</button>
    </div>}
    {speech && page==='gaze' ? <>
      <div className="face-tools"><label><input type="checkbox" checked={linked} onChange={e=>{
        setLinked(e.target.checked);
        if (e.target.checked) {
          const weights = { ...pose.weights };
          for (const axis of ['Left','Right','Up','Down']) weights['rightLook'+axis] = weights['leftLook'+axis] ?? 0;
          change({ ...pose, weights });
        }
      }}/> Link eyes</label></div>
      {gaze('left',true)}{gaze('left',false)}
      {!linked && <>{gaze('right',true)}{gaze('right',false)}</>}
      <small>Negative moves left or down. Positive moves right or up.</small>
    </> : Object.entries(speech ? { ...channels, lipRound: 'Round lips', tongueUp: 'Lift tongue' } : channels).map(([key, label]) => {
      const value = Math.round((pose.weights?.[key] ?? 0) * 100);
      const playing = pose.speaking && ['smile','jawOpen','lipRound','tongueUp'].includes(key);
      return <label key={key}><span>{label}<output>{playing ? 'Clip' : value+'%'}</output></span>
        <input type="range" min={0} max={100} disabled={playing} value={value} aria-label={label}
          onChange={e => change({ ...pose, weights: { ...pose.weights, [key]: +e.target.value / 100 } })}/>
      </label>;
    })}
    {speech && <button aria-pressed={!!pose.speaking} onClick={()=>change({...pose,speaking:!pose.speaking})}>
      {pose.speaking ? 'Stop speech' : 'Play speech'} · silent
    </button>}
    <div className="face-tools">
      <button onClick={focus}>Frame face</button>
      <button onClick={() => change({ ...pose, speaking: false, weights: {} })}>Reset face</button>
    </div>
  </div>;
}

type Point = [number, number];
type Crop = { center: Point; width: number };
type Views = { source: string; color: string; clay: string; wire: string };
type ImageRef = { size: Point; checksum: string; png: string; path: string };
type Confidence = 'visible' | 'uncertain' | 'occluded';
type Mark = { model?: Point; reference?: Point; confidence: Confidence };
type Guides = {
  source: string; reference: string; size: Point; crop: Crop;
  anchors: (Mark | null)[]; checks: (Mark | null)[];
};
type Contact = { projected: Point; error: number; triangle: number; position: number[] };
type Fit = { matrix: number[]; rms: number; anchors: (Contact | null)[]; checks: (Contact | null)[] };
type Sculpt = {
  before: Views[]; after: Views[]; moved: number; added: number; triangles: number; max_depth_percent: number;
  shape: { mouth_height: number; chin_height: number; profile_before_px: number[] | null; profile_after_px: number[] | null;
    overlay: [number,number,number] | null } | null;
};
const proportions = { cheek_width: 0, jaw_width: 0, length: 0, match_front: false };
const dimensions = [['cheek_width','Cheek width'],['jaw_width','Jaw width'],['length','Lower face length']] as const;
const profileLabels = ['Bridge at eye level','Nose tip','Lip seam','Chin pad'];
type Side = { image: ImageRef; marks: (Point | null)[]; facing_left: boolean };
const defaults = { eyes: 0.8, nose: 0.55, lips: 0.7, cheeks: 0.3, detail: 2 };
const defaultEyes = { enabled: false, iris: '#eca935', size: 1, shine: 0.95, lashes: 0.8, brows: 0.65 };
const eyeSliders = [
  ['size', 'Iris size', 75, 120], ['shine', 'Highlights', 0, 100],
  ['lashes', 'Lashes', 0, 100], ['brows', 'Brow depth', 0, 100],
] as const;
const features = ['eyes', 'nose', 'lips', 'cheeks'] as const;

const labels = ['Left eye · outer', 'Left eye · inner', 'Right eye · inner', 'Right eye · outer',
  'Left lip corner', 'Right lip corner', 'Chin', 'Nose tip', 'Left upper lid', 'Right upper lid', 'Lip seam'];
const empty = (): Mark => ({ confidence: 'visible' });
const initial: Crop = { center: [0.5, 0.105], width: 0.15 };
const overview: Crop = { center: [0.5, 0.5], width: 1 };
const jsonFiles = [{ name: 'Face guides', extensions: ['json'] }];
const png = (s: string) => 'data:image/png;base64,' + s;
const complete = (m: Mark) => !!(m.model && m.reference);

function ProfileEditor({ side, change, done, cancel }: {
  side: Side; change: (next: Side) => void; done: () => void; cancel: () => void;
}) {
  const { image, marks } = side;
  const [crop, setCrop] = useState(() => centered(marks.filter((p): p is Point => !!p), image.size));
  const [framing, setFraming] = useState(!marks.some(Boolean));
  const [index, setIndex] = useState(0);
  const span = crop.width, x = crop.center[0]-span/2, y = crop.center[1]-span/2;
  const pick = (event: MouseEvent<SVGSVGElement>) => {
    const [u,v] = cursor(event);
    const p: Point = [x+u*span,y+v*span];
    if (p.some((value,i)=>value<0 || value>=image.size[i])) return;
    if (framing) {
      setCrop({center:p,width:Math.max(16,Math.max(...image.size)*0.22)});
      setFraming(false);
    } else {
      change({...side,marks:marks.map((old,i)=>i===index?p:old)});
      setIndex(Math.min(3,index+1));
    }
  };
  return <div className="profile-editor">
    <div>
      <div className="face-tools">
        <button onClick={()=>{ setCrop(centered([],image.size)); setFraming(!framing); }}>{framing?'Use full image':'Recenter'}</button>
        <input type="range" aria-label="Profile zoom" min={1} max={48} step={0.25} disabled={framing}
          value={Math.max(...image.size)/span} onChange={e=>setCrop({...crop,width:Math.max(...image.size)/+e.target.value})}/>
      </div>
      <svg className="face-map" aria-label="Side drawing" viewBox={[x,y,span,span].join(' ')} onClick={pick}>
        <image href={png(image.png)} width={image.size[0]} height={image.size[1]}/>
        {marks.map((p,i)=>p && <g key={i}>
          <circle cx={p[0]} cy={p[1]} r={span/80} stroke="#12202a" fill={i===index?'#fff':'#65ffdc'} strokeWidth={span/350}/>
          <text x={p[0]+span/55} y={p[1]} fill="white" stroke="#12202a" strokeWidth={span/250} paintOrder="stroke" fontSize={span/32}>{i+1}</text>
        </g>)}
      </svg>
    </div>
    <div className="sculpt-options">
      <h3>Side reference</h3>
      <select aria-label="Profile direction" value={side.facing_left?'left':'right'}
        onChange={e=>change({...side,facing_left:e.target.value==='left'})}>
        <option value="left">Nose points left</option><option value="right">Nose points right</option>
      </select>
      <p>{framing?'Click the center of the side view.':'Choose a point and mark it on the profile.'}</p>
      {profileLabels.map((name,i)=><button key={name} disabled={framing} aria-pressed={i===index} onClick={()=>setIndex(i)}>
        {i+1}. {name} {marks[i]?'✓':''}
      </button>)}
      <small>Use the forward bulge of the chin above its bottom edge. Mark the skin, away from bangs or clothing.</small>
      <button className="primary" disabled={!marks.every(Boolean)} onClick={done}>Use these marks</button>
      <button onClick={cancel}>Cancel</button>
    </div>
  </div>;
}
function cursor(e: MouseEvent<SVGSVGElement>): Point {
  const b = e.currentTarget.getBoundingClientRect();
  return [(e.clientX - b.left) / b.width, (e.clientY - b.top) / b.height];
}
function centered(points: Point[], size: Point): Crop {
  if (!points.length) return { center: [size[0]/2, size[1]/2], width: Math.max(...size) };
  const xs = points.map(p => p[0]), ys = points.map(p => p[1]);
  const w = Math.max(...xs)-Math.min(...xs), h = Math.max(...ys)-Math.min(...ys);
  return { center: [Math.min(...xs)+w/2, Math.min(...ys)+h/2], width: Math.max(16, Math.max(w,h)*2) };
}

export function FaceAlignment({ id, front, choose, close, saved }: {
  id: string; front?: string; choose: () => Promise<string | null>; close: () => void;
  saved: (asset: Asset) => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [model, setModel] = useState<Views>();
  const [reference, setReference] = useState<ImageRef>();
  const [crop, setCrop] = useState(initial);
  const [windowRef, setWindowRef] = useState<Crop>(overview);
  const [marks, setMarks] = useState<Mark[]>(() => labels.map(empty));
  const [active, setActive] = useState(0);
  const [layer, setLayer] = useState<'color'|'wire'|'clay'>('color');
  const [fit, setFit] = useState<Fit>();
  const [alpha, setAlpha] = useState(45);
  const [busy, setBusy] = useState('Opening model…');
  const [issue, setIssue] = useState('');
  const [notice, setNotice] = useState('');
  const [framing, setFraming] = useState<'model'|'reference'>();
  const [showPoints, setShowPoints] = useState(true);
  const [sculpting, setSculpting] = useState(false);
  const [settings, setSettings] = useState(defaults);
  const [sculptTab, setSculptTab] = useState<'depth'|'shape'|'eyes'>('depth');
  const [eyes, setEyes] = useState(defaultEyes);
  const [head, setHead] = useState(proportions);
  const [side, setSide] = useState<Side>();
  const [draftSide, setDraftSide] = useState<Side>();
  const [sideAlpha, setSideAlpha] = useState(0);
  function sculptSettings() {
    if (!side && !head.match_front && !dimensions.some(([key])=>head[key])) return settings;
    return {...settings,head:{...head,profile:side && {
      size:side.image.size,marks:side.marks,facing_left:side.facing_left,
    }}};
  }
  function resetHead() {
    setEyes(defaultEyes);
    setHead(proportions); setSide(undefined); setDraftSide(undefined); setSideAlpha(0);
  }
  function applySide(next?: Side) {
    adjust(settings); setSide(next); setDraftSide(undefined); setSideAlpha(0);
    if (next) setAngle(next.facing_left ? 3 : 4);
  }
  const [preview, setPreview] = useState<Sculpt>();
  const [rig, setRig] = useState<ArrayBuffer>();
  const [cel, setCel] = useState(defaultCel);
  const [useCel, setUseCel] = useState(false);
  const [speechPath,setSpeechPath] = useState<string>();
  const [stats, setStats] = useState<MeshStats | null>(null);
  const [pose, setPose] = useState(neutral);
  const [focus, setFocus] = useState(1);
  const [angle, setAngle] = useState(0);
  const overlay = side && angle===(side.facing_left ? 3 : 4) ? preview?.shape?.overlay : null;
  const ticket = useRef('');
  function expire() {
    const previous = ticket.current;
    ticket.current = '';
    if (previous) void invoke('refinement_session', { ticket: previous, active: false }).catch(() => {});
  }
  function adjust(next: typeof defaults) {
    expire(); setPreview(undefined); setSettings(next); setIssue('');
  }
  function back() {
    setRig(undefined);
    adjust(settings); setSculpting(false); setNotice(''); setLayer('color');
  }
  function previewRig() {
    const {enabled, iris, ...detail} = eyes;
    const eye_style = enabled ? {...detail, iris: [1,3,5].map(i=>parseInt(iris.slice(i,i+2),16))} : undefined;
    expire();
    setPreview(undefined);
    setStats(null);
    setPose(neutral);
    void run('Building eyelids, mouth and body rig…', async () => {
      const key = crypto.randomUUID();
      ticket.current = key;
      await invoke('refinement_session', { ticket: key, active: true });
      if (ticket.current !== key) return;
      const bytes = await invoke<ArrayBuffer>('preview_expression_rig', {
        id, path: reference!.path, guides: recipe(), settings: {...sculptSettings(), eye_style}, ticket: key, speechPath,
      });
      if (ticket.current === key) { setLayer('color'); setRig(bytes); }
    });
  }
  function previewSculpt() {
    expire();
    setPreview(undefined);
    if (!sculpting) { setLayer('clay'); setAngle(0); setSculpting(true); }
    void run('Sculpting and checking the mesh…', async () => {
      const key = crypto.randomUUID();
      ticket.current = key;
      await invoke('refinement_session', { ticket: key, active: true });
      if (ticket.current !== key) return;
      const candidate = await invoke<Sculpt>('preview_face_sculpt', {
        id, path: reference!.path, guides: recipe(), settings: sculptSettings(), ticket: key,
      });
      if (ticket.current === key) setPreview(candidate);
    });
  }
  function saveSculpt() {
    void run('Saving a separate copy…', async () => {
      const asset = await invoke<Asset>('save_face_sculpt', {
        cel: rig && useCel ? cel : undefined,
        id, path: reference!.path, guides: recipe(), ticket: ticket.current,
      });
      saved(asset);
    });
  }
  const current = marks[active];
  const done = marks.slice(0,7).filter(m => complete(m) && m.confidence !== 'occluded').length;
  const hits = fit ? [...fit.anchors, ...fit.checks] : [];
  const changing = !!busy || !!framing;

  async function run(message: string, work: () => Promise<void>) {
    setBusy(message); setIssue(''); setNotice('');
    try { await work(); }
    catch (e) { setIssue(String(e)); }
    finally { setBusy(''); }
  }
  function clear() {
    resetHead();
    setFit(undefined); setMarks(labels.map(empty)); setActive(0); setIssue(''); setNotice('');
  }
  async function loadImage(path: string) {
    const image = await invoke<ImageRef>('face_reference', { path });
    clear();
    setReference({ ...image, path });
    setWindowRef(centered([], image.size));
    setFraming('reference');
  }
  const render = (crop: Crop) => invoke<Views>('face_views', { id, crop });
  useEffect(() => {
    const node = dialog.current!;
    node.showModal();
    void run('Opening model…', async () => {
      setModel(await render(initial));
      if (front) await loadImage(front);
    });
    return () => { expire(); node.close(); };
  }, []);

  function update(m: Mark) {
    setMarks(marks.map((old,i) => i === active ? m : old));
    setFit(undefined); setIssue(''); setNotice('');
  }
  function place(side: 'model'|'reference', point: Point) {
    const wasComplete = complete(current);
    const next = { ...current, [side]: point };
    update(next);
    if (!wasComplete && complete(next) && active < 6) setActive(active+1);
  }
  function pickModel(e: MouseEvent<SVGSVGElement>) {
    if (busy || !model) return;
    const [x,y] = cursor(e);
    if (framing === 'model') {
      const next: Crop = { center: [x,y], width: 0.15 };
      void run('Rendering crop…', async () => {
        setModel(await render(next)); setCrop(next); setFraming(undefined);
      });
    } else if (!framing) place('model', [Math.floor(x*384), Math.floor(y*384)]);
  }
  function pickReference(e: MouseEvent<SVGSVGElement>) {
    if (!reference || busy) return;
    const [x,y] = cursor(e);
    const p: Point = [rx+x*span,ry+y*span];
    if (p.some((v,i) => v<0 || v>=reference.size[i])) return;
    if (framing === 'reference') {
      setWindowRef({center:p, width:Math.max(16, Math.max(...reference.size)*0.16)});
      setFraming(undefined); setIssue('');
    } else if (!framing) place('reference',p);
  }
  function recipe(): Guides {
    const pairs = marks.map(m => complete(m) ? m : null);
    return { source:model!.source, reference:reference!.checksum, size:reference!.size,
      crop, anchors:pairs.slice(0,7), checks:pairs.slice(7) };
  }
  const solve = (guides: Guides, destination: string|null = null) =>
    invoke<Fit>('align_face', { id, path:reference!.path, guides, destination });
  async function load() {
    const path = await open({ multiple:false, filters:jsonFiles });
    if (!path) return;
    const g = await invoke<Guides>('read_face_guides', { path });
    if (g.source !== model?.source || g.reference !== reference?.checksum) throw Error('Choose the original model and reference for these guides.');
    const result = await solve(g);
    const views = await render(g.crop);
    resetHead();
    const next = [...g.anchors,...g.checks].map(p => p ?? empty());
    setModel(views); setCrop(g.crop); setFraming(undefined);
    setWindowRef(centered(next.flatMap(p=>p.reference ? [p.reference] : []),g.size));
    setActive(0); setMarks(next); setFit(result);
  }
  async function exportGuides() {
    const destination = await save({defaultPath:'face-guides.json',filters:jsonFiles});
    if (!destination) return;
    setFit(await solve(recipe(),destination));
    setNotice('Guide file saved. Source model unchanged.');
  }

  const span = windowRef.width;
  const rx = windowRef.center[0]-span/2, ry = windowRef.center[1]-span/2;
  const marksFor = (side: 'model'|'reference') => showPoints && !framing && marks.map((m,i) => {
    const p = m[side];
    if (!p || m.confidence === 'occluded') return null;
    const unit = side === 'model' ? 1 : span/384;
    const [x,y] = side === 'model' ? [p[0]+0.5,p[1]+0.5] : p;
    const color = i===active ? '#fff' : i>=7 ? '#ffb454' : '#65ffdc';
    const target = side === 'reference' && hits[i]?.projected;
    return <g key={i}>
      {target && <><line x1={x} y1={y} x2={target[0]} y2={target[1]} stroke="#ff566d" strokeWidth={2*unit}/>
        <circle cx={target[0]} cy={target[1]} r={2.8*unit} fill="#ff566d"/></>}
      <circle cx={x} cy={y} r={(i===active ? 6 : 4)*unit} fill="none" stroke="#15191d" strokeWidth={3*unit}/>
      <circle cx={x} cy={y} r={(i===active ? 6 : 4)*unit} fill="none" stroke={color} strokeWidth={1.8*unit}/>
    </g>;
  });
  const instruction = framing ? 'Click the center of the face on the '+framing+'.' :
    !reference ? 'Choose a front image to start.' :
    labels[active]+' · '+(!current.model ? 'Click the model.' : !current.reference ? 'Click the same point on the reference.' : 'Click either view to adjust.');
  return <dialog ref={dialog} className="cleanup-preview face-dialog" aria-labelledby="face-heading"
    onCancel={e=>{ e.preventDefault(); if (!busy) draftSide ? setDraftSide(undefined) : sculpting ? back() : close(); }}>
    {rig ? <>
      <div className="repair-controls">
        <h2 id="face-heading">Expression rig</h2>
        <select aria-label="Expression shading" disabled={!!busy} value={useCel?'cel':layer} onChange={e=>{
          setUseCel(e.target.value==='cel');
          setLayer(e.target.value==='cel'?'color':e.target.value as typeof layer);
        }}>
          <option value="color">Texture</option><option value="cel">Cel</option><option value="clay">Clay</option><option value="wire">Wire</option>
        </select>
        <button disabled={!!busy} onClick={() => { setRig(undefined); setLayer('clay'); previewSculpt(); }}>Back to sculpt</button>
      </div>
      <div className="expression-layout">
        <div className="viewport-stage">
          <Viewport model={rig} pose={pose} cel={cel} shading={useCel?'Cel':layer==='clay'?'Clay':'Material'} wireframe={layer==='wire'}
            onStats={setStats} onError={setIssue} frameRequest={0} faceRequest={focus}/>
        </div>
        <div className="sculpt-options">
          <label><span>Turn head<output>{pose.degrees}°</output></span>
            <input type="range" min={-25} max={25} value={pose.degrees}
              onChange={e => setPose({ ...pose, degrees: +e.target.value })}/>
          </label>
          <ExpressionControls pose={pose} change={setPose} speech={stats?.speech} focus={() => setFocus(n => n+1)}/>
          {useCel && <CelControls value={cel} change={setCel} disabled={!!busy}/>}
        </div>
      </div>
      <footer>
        <div aria-live="polite">{issue ? <p role="alert">{issue}</p> : busy || (useCel
          ? 'Saves the rest pose with Studio lighting. Other viewers use the original material.'
          : 'Saves a separate copy with all expressions at zero.')}</div>
        <button className="primary" disabled={!!busy || !stats?.expressions || !!issue} onClick={saveSculpt}>Save expression rig</button>
      </footer>
    </> : draftSide ? <>
      <h2 id="face-heading">Mark the profile</h2>
      <ProfileEditor side={draftSide} change={setDraftSide} cancel={()=>setDraftSide(undefined)} done={()=>applySide(draftSide)}/>
    </> : sculpting ? <>
      <div className="repair-controls">
        <h2 id="face-heading">Neutral face sculpt</h2>
        <select aria-label="Sculpt shading" value={layer} onChange={e=>setLayer(e.target.value as typeof layer)}>
          <option value="clay">Clay</option><option value="color">Texture</option><option value="wire">Wire</option>
        </select>
        {['Front', '+35°', '−35°', 'Left profile', 'Right profile'].map((name,i)=><button key={name} aria-pressed={angle===i} onClick={()=>setAngle(i)}>{name}</button>)}
        <button disabled={!!busy} onClick={back}>Back to guides</button>
      </div>
      <div className="face-layout sculpt-layout">
        {(['before','after'] as const).map(stage=><div key={stage}>
          <h3>{stage==='before'?'Original':'Sculpt preview'}</h3>
          {preview ? <svg className="face-map" aria-label={stage+' face'} viewBox="0 0 384 384">
            <image href={png(preview[stage][angle][layer])} width={384} height={384}/>
            {side && overlay && sideAlpha>0 && <image href={png(side.image.png)}
              opacity={sideAlpha/100} x={overlay[1]} y={overlay[2]}
              width={overlay[0]*side.image.size[0]} height={overlay[0]*side.image.size[1]}/>}
          </svg> :
            <div className="face-map sculpt-empty">{busy ? 'Rendering…' : 'Update preview to compare'}</div>}
        </div>)}
        <div className="sculpt-options head-options">
          <div className="face-tools">
            <button aria-pressed={sculptTab==='depth'} onClick={()=>setSculptTab('depth')}>Depth</button>
            <button aria-pressed={sculptTab==='shape'} onClick={()=>setSculptTab('shape')}>Head shape</button>
            <button aria-pressed={sculptTab==='eyes'} onClick={()=>setSculptTab('eyes')}>Eyes</button>
          </div>
          {sculptTab==='eyes' ? <>
            <label className="match-front"><input type="checkbox" checked={eyes.enabled} disabled={!!busy}
              onChange={e=>setEyes({...eyes,enabled:e.target.checked})}/> Illustrated eyes</label>
            <small>Use Preview expressions to see these changes. The static sculpt keeps the source eyes.</small>
            {eyes.enabled && <>
              <label><span>Iris color<output>{eyes.iris}</output></span>
                <input type="color" value={eyes.iris} disabled={!!busy} onChange={e=>setEyes({...eyes,iris:e.target.value})}/>
              </label>
              {eyeSliders.map(([key,label,min,max])=><label key={key}>
                <span>{label}<output>{Math.round(eyes[key]*100)}%</output></span>
                <input type="range" min={min} max={max} step={5} value={Math.round(eyes[key]*100)} disabled={!!busy}
                  onChange={e=>setEyes({...eyes,[key]:+e.target.value/100})}/>
              </label>)}
            </>}
          </> : sculptTab==='shape' ? <>
            <label className="match-front"><input type="checkbox" checked={head.match_front} disabled={!!busy} onChange={e=>{
              adjust(settings); setHead({...head,match_front:e.target.checked});
            }}/> Match front heights</label>
            {dimensions.map(([key,label])=><label key={key}>
              <span>{label}<output>{Math.round(head[key]*100)}%</output></span>
              <input type="range" disabled={!!busy} min={-12} max={12} value={Math.round(head[key]*100)} onChange={e=>{
                adjust(settings); setHead({...head,[key]:+e.target.value/100});
              }}/>
            </label>)}
            <button disabled={!!busy} onClick={()=>run('Opening side view…',async()=>{
              const path=await choose();
              if (!path) return;
              const image=await invoke<ImageRef>('face_reference',{path});
              setDraftSide({image:{...image,path},marks:[null,null,null,null],facing_left:true});
            })}>{side?'Replace profile':'Choose profile'}</button>
            {side ? <div className="face-tools">
              <button disabled={!!busy} onClick={()=>setDraftSide(side)}>Edit marks</button>
              <button disabled={!!busy} onClick={()=>applySide()}>Remove</button>
            </div> : <small>Without side marks, depth is estimated.</small>}
            {preview?.shape?.profile_after_px && <small>Side fit · nose, lips, chin<br/>
              {preview.shape.profile_after_px.map(v=>Math.abs(v).toFixed(2)).join(' / ')} px remaining</small>}
          </> : <>
          <small>Depth by feature</small>
          {features.map(key=><label key={key}>
            <span>{key}<output>{Math.round(settings[key]*100)}%</output></span>
            <input type="range" min={0} max={100} step={5} disabled={!!busy} value={settings[key]*100}
              onChange={e=>adjust({...settings,[key]:+e.target.value/100})}/>
          </label>)}
          <label>Local subdivision
            <select value={settings.detail} disabled={!!busy} onChange={e=>adjust({...settings,detail:+e.target.value})}>
              <option value={0}>Original mesh</option><option value={1}>One pass</option><option value={2}>Two passes</option>
            </select>
          </label>
          </>}
          <button disabled={!!busy} onClick={()=>{resetHead(); adjust(defaults);}}>Reset settings</button>
        </div>
      </div>
      {overlay && <div className="face-tools">
        <label htmlFor="side-opacity">Profile overlay · {sideAlpha}%</label>
        <input id="side-opacity" type="range" min={0} max={100} value={sideAlpha} onChange={e=>setSideAlpha(+e.target.value)}/>
      </div>}
      <div className="face-tools">
        <small>Speech · {speechPath?.split(/[\\/]/).pop() ?? 'Built-in demo'}</small>
        <button disabled={!!busy} onClick={()=>run('Choosing cues…',async()=>{
          const path = await open({ multiple: false, filters: [{name:'Speech cues',extensions:['json']}] });
          if (path) setSpeechPath(path);
        })}>Load speech JSON</button>
        {speechPath && <button disabled={!!busy} onClick={()=>{setSpeechPath(undefined);setIssue('');}}>Use demo</button>}
        <small>Preview expressions adds eye and mouth controls to an A-pose rig.</small>
      </div>
      <footer>
        <div aria-live="polite">{issue ? <p role="alert">{issue}</p> : busy || (preview ?
          preview.moved.toLocaleString()+' moved · '+preview.added.toLocaleString()+' added · '+preview.triangles.toLocaleString()+' triangles' :
          'Changes need a new preview.')}</div>
        <button disabled={!!busy || !!preview || !features.some(k=>settings[k]>0)} onClick={previewSculpt}>Update preview</button>
        <button disabled={!!busy || !preview || !!issue} onClick={previewRig}>Preview expressions</button>
        <button className="primary" disabled={!!busy || !preview || !!issue} onClick={saveSculpt}>{eyes.enabled?'Save static sculpt':'Save sculpted copy'}</button>
      </footer>
    </> : <>
    <div className="repair-controls">
      <h2 id="face-heading">Face alignment</h2>
      <button disabled={!!busy} onClick={()=>run('Opening image…',async()=>{ const path=await choose(); if(path) await loadImage(path); })}>Choose reference</button>
      <button disabled={!!busy || !reference || !model} onClick={()=>run('Reading guides…',load)}>Load guides</button>
      <button onClick={close} disabled={!!busy}>Close</button>
    </div>
    <div className="face-layout">
      <div>
        <div className="face-tools">
          <select aria-label="Model shading" value={layer} onChange={e=>setLayer(e.target.value as typeof layer)}>
            <option value="color">Texture</option><option value="clay">Clay</option><option value="wire">Wire</option>
          </select>
          <button disabled={!!busy || marks.some(m=>m.model) || framing==='reference'}
            title="Clear model points before changing the crop"
            onClick={()=>run('Rendering…',async()=>{
              const next=framing==='model' ? initial : overview;
              setModel(await render(next)); setCrop(next); setFraming(next===overview ? 'model' : undefined);
            })}>{framing==='model'?'Default crop':'Recenter'}</button>
          <select aria-label="Model crop width" value={crop.width} disabled={changing || marks.some(m=>m.model)}
            onChange={e=>{const next={...crop,width:Number(e.target.value)};void run('Rendering…',async()=>{setModel(await render(next));setCrop(next);});}}>
            {[0.075,0.15,0.3,0.6,1].map(w=><option key={w} value={w}>{w*100}%</option>)}
          </select>
        </div>
        <svg className="face-map" viewBox="0 0 384 384" aria-label="Model front view" onClick={pickModel}>
          {model && <image href={png(model[layer])} width={384} height={384}/>}
          {marksFor('model')}
        </svg>
      </div>
      <div>
        <div className="face-tools">
          <button disabled={!reference || !!busy || framing==='model'} onClick={()=>{
            if (framing==='reference') setFraming(undefined);
            else { setWindowRef(centered([],reference!.size));setFraming('reference'); }
          }}>{framing==='reference'?'Use full image':'Recenter'}</button>
          <input type="range" aria-label="Reference zoom" disabled={!reference || changing} min={1} max={32} step={0.25}
            value={reference ? Math.max(...reference.size)/span : 1}
            onChange={e=>setWindowRef({...windowRef,width:Math.max(...reference!.size)/Number(e.target.value)})}/>
        </div>
        <svg className="face-map" aria-label="Reference and overlay" viewBox={[rx,ry,span,span].join(' ')} onClick={pickReference}>
          {reference && <image href={png(reference.png)} width={reference.size[0]} height={reference.size[1]}/>}
          {fit && !framing && model && <image href={png(model[layer])} width={384} height={384} opacity={alpha/100} transform={'matrix('+fit.matrix.join(' ')+')'}/>}
          {marksFor('reference')}
        </svg>
      </div>
      <div className="face-guides">
        <small>Fit · screen left to right</small>
        {labels.map((name,i)=><div key={name}>
          {i===7 && <small>Checks · excluded from fit</small>}
          <button aria-pressed={i===active} disabled={changing} onClick={()=>{setActive(i);setShowPoints(true);}}>
            {name}<span>{marks[i].confidence==='occluded'?'Skip':hits[i] ? hits[i]!.error.toFixed(2)+' px' :
              complete(marks[i])?'✓':marks[i].model || marks[i].reference?'½':'–'}</span>
          </button>
        </div>)}
      </div>
    </div>
    <div className="face-tools">
      <select aria-label="Guide confidence" value={current.confidence} disabled={changing || !complete(current)}
        onChange={e=>update({...current,confidence:e.target.value as Confidence})}>
        <option value="visible">Visible</option><option value="uncertain">Uncertain</option><option value="occluded">Ignore</option>
      </select>
      <button disabled={changing} onClick={()=>update(empty())}>Clear point</button>
      <button disabled={changing} onClick={clear}>Clear all</button>
      <label><input type="checkbox" checked={showPoints} onChange={e=>setShowPoints(e.target.checked)}/> Points</label>
      {fit && <label>Overlay <input aria-label="Overlay opacity" type="range" min={0} max={100} value={alpha} onChange={e=>setAlpha(+e.target.value)}/></label>}
    </div>
    <footer>
      <div aria-live="polite">{issue ? <p role="alert">{issue}</p> : busy || notice ||
        (fit ? 'Fit RMS '+fit.rms.toFixed(2)+' px · red dots show projections' : instruction)}</div>
      <button className="primary" disabled={changing || !reference || !model || done<3}
        onClick={()=>run('Fitting…',async()=>{setFit(await solve(recipe()));})}>Fit view · {done}/7</button>
      <button disabled={changing || !fit} onClick={()=>run('Saving…',exportGuides)}>Save guides</button>
      <button className="primary" disabled={changing || !fit || done!==7} onClick={previewSculpt}
        title="Fit all seven anchors to preview depth changes">Preview sculpt</button>
    </footer>
    </>}
  </dialog>;
}
