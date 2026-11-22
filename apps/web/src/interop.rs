use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
const HOME = { lat: 5.6, lon: -0.19, offset: [-6, -46] };

let activeGeneration = 0;
let teardown = null;
let renderCount = 0;
let threeModule = null;
let landMask = null;
let activeMount = null;

function toVector(lat, lon) {
  const phi = (90 - lat) * Math.PI / 180;
  const theta = (lon + 180) * Math.PI / 180;
  return [-Math.sin(phi) * Math.cos(theta), Math.cos(phi), Math.sin(phi) * Math.sin(theta)];
}

export async function initGlobe(mount = document.querySelector('[data-globe-host]')) {
  disposeGlobe();
  const generation = activeGeneration;
  renderCount = 0;
  if (!mount) return;
  activeMount = mount;
  const routeColour = getComputedStyle(mount).getPropertyValue('--rx-coffee-bright').trim() || '#d2a06f';
  const initialLongitude = Number(mount.dataset.initialLongitude);
  const routeLoopSeconds = Number(mount.dataset.routeLoopSeconds) || 5;
  const regions = Array.from(mount.querySelectorAll('[data-region]'), element => ({
    lat: Number(element.dataset.lat),
    lon: Number(element.dataset.lon),
    offset: [Number(element.dataset.offsetX), Number(element.dataset.offsetY)],
    revealOrder: Number(element.dataset.revealOrder),
  }));

  // The host can be created before the page puts it in the document: a view rendered
  // after client-side navigation is built first and inserted a moment later. With the
  // library and the mask already loaded, the awaits below finish within that moment,
  // so giving up on a host that is not attached yet left the globe blank until a
  // reload. Wait for it instead, for as long as this is still the globe wanted.
  const attached = async () => {
    for (let frame = 0; frame < 600 && !mount.isConnected; frame++) {
      await new Promise(resolve => requestAnimationFrame(resolve));
      if (generation !== activeGeneration) return false;
    }
    return generation === activeGeneration && mount.isConnected;
  };
  const THREE = threeModule ??= await import('/vendor/three.module.min.js');
  landMask ??= new Uint8Array(await (await fetch('/assets/land-mask.bin')).arrayBuffer());
  const mask = landMask;
  if (!(await attached())) return;
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, powerPreference: 'high-performance' });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  renderer.setClearAlpha(0);
  mount.appendChild(renderer.domElement);

  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(21, 1, 0.1, 100);
  camera.position.set(0, 0, 6.4);
  const world = new THREE.Group();
  world.rotation.x = 0.26;
  world.rotation.y = -(90 + initialLongitude) * Math.PI / 180;
  scene.add(world);

  const body = new THREE.Mesh(
    new THREE.SphereGeometry(0.985, 96, 96),
    new THREE.ShaderMaterial({
      uniforms: { uCore: { value: new THREE.Color('#0b0b0f') }, uRim: { value: new THREE.Color('#9a5f2e') } },
      vertexShader: `varying vec3 vNormal; varying vec3 vView; void main(){vec4 mv=modelViewMatrix*vec4(position,1.0);vNormal=normalize(normalMatrix*normal);vView=normalize(-mv.xyz);gl_Position=projectionMatrix*mv;}`,
      fragmentShader: `uniform vec3 uCore;uniform vec3 uRim;varying vec3 vNormal;varying vec3 vView;void main(){float facing=max(dot(vNormal,vView),0.0);float key=clamp(dot(vNormal,normalize(vec3(-0.45,0.6,0.65))),0.0,1.0);float rim=pow(1.0-facing,8.0);vec3 colour=uCore+vec3(0.05)*pow(key,2.2)+uRim*rim*0.6;gl_FragColor=vec4(colour,1.0);}`,
    })
  );
  world.add(body);

  const onLand = (lat, lon) => {
    const x = Math.min(511, Math.floor(((lon + 180) / 360) * 512));
    const y = Math.min(255, Math.floor(((90 - lat) / 180) * 256));
    const index = y * 512 + x;
    return ((mask[index >> 3] >> (index & 7)) & 1) === 1;
  };
  const home = new THREE.Vector3(...toVector(HOME.lat, HOME.lon));
  const positions = [];
  const reach = [];
  const golden = Math.PI * (3 - Math.sqrt(5));
  const point = new THREE.Vector3();
  for (let i = 0; i < 34000; i++) {
    const y = 1 - (i / 33999) * 2;
    const radius = Math.sqrt(Math.max(0, 1 - y * y));
    const theta = golden * i;
    const x = Math.cos(theta) * radius;
    const z = Math.sin(theta) * radius;
    const lat = Math.asin(y) * 180 / Math.PI;
    let lon = Math.atan2(z, -x) * 180 / Math.PI - 180;
    if (lon < -180) lon += 360;
    if (!onLand(lat, lon)) continue;
    positions.push(x, y, z);
    point.set(x, y, z);
    reach.push(1 - Math.min(1, Math.max(0, (point.angleTo(home) - 0.16) / 0.4)));
  }
  const land = new THREE.BufferGeometry();
  land.setAttribute('position', new THREE.Float32BufferAttribute(new Float32Array(positions), 3));
  land.setAttribute('aReach', new THREE.Float32BufferAttribute(new Float32Array(reach), 1));
  const dotScale = { value: 1 };
  const dots = new THREE.Points(land, new THREE.ShaderMaterial({
    transparent: true, depthWrite: false,
    uniforms: { uSize: { value: 0.0105 }, uScale: dotScale, uPlain: { value: new THREE.Color('#f1f1f6') }, uReach: { value: new THREE.Color('#c08a5e') } },
    vertexShader: `attribute float aReach;uniform float uSize;uniform float uScale;varying float vReach;varying float vFacing;void main(){vec4 mv=modelViewMatrix*vec4(position,1.0);vec3 n=normalize(normalMatrix*position);vFacing=clamp(dot(n,normalize(-mv.xyz)),0.0,1.0);vReach=aReach;float taper=mix(0.45,1.0,smoothstep(0.0,0.55,vFacing));gl_PointSize=uSize*uScale*taper/-mv.z;gl_Position=projectionMatrix*mv;}`,
    fragmentShader: `uniform vec3 uPlain;uniform vec3 uReach;varying float vReach;varying float vFacing;void main(){float alpha=smoothstep(0.0,0.3,vFacing)*mix(0.88,1.0,vReach);gl_FragColor=vec4(mix(uPlain,uReach,vReach),alpha);}`,
  }));
  world.add(dots);

  const arcs = new THREE.Group();
  const arcClocks = [];
  const arcReveals = [];
  world.add(arcs);
  regions.forEach((region, index) => {
    const from = home.clone();
    const to = new THREE.Vector3(...toVector(region.lat, region.lon));
    const angle = from.angleTo(to);
    const mid = from.clone().add(to).normalize().multiplyScalar(1.16 + angle / Math.PI * 0.72);
    const curve = new THREE.QuadraticBezierCurve3(from.clone().multiplyScalar(1.004), mid, to.clone().multiplyScalar(1.004));
    const uTime = { value: index * 0.37 };
    const uProgress = { value: reduced ? 1 : 0 };
    const uCycleOpacity = { value: 1 };
    arcClocks.push(uTime);
    arcReveals.push({ uniform: uProgress, visibility: uCycleOpacity, order: region.revealOrder });
    arcs.add(new THREE.Mesh(new THREE.TubeGeometry(curve, 96, 0.005, 5, false), new THREE.ShaderMaterial({
      transparent: true, depthWrite: false,
      uniforms: { uTime, uProgress, uCycleOpacity, uColour: { value: new THREE.Color(routeColour) } },
      vertexShader: `varying float vT;void main(){vT=uv.x;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.0);}`,
      fragmentShader: `uniform float uTime;uniform float uProgress;uniform float uCycleOpacity;uniform vec3 uColour;varying float vT;void main(){float ends=smoothstep(0.0,0.1,vT)*smoothstep(1.0,0.9,vT);float reveal=1.0-smoothstep(uProgress,uProgress+0.045,vT);float front=smoothstep(0.085,0.0,abs(vT-uProgress));float head=fract(uTime*0.16);float pulse=smoothstep(0.1,0.0,abs(fract(vT-head+0.5)-0.5));gl_FragColor=vec4(uColour,ends*reveal*uCycleOpacity*(0.42+pulse*0.8+front*0.9));}`,
    })));
  });

  const anchors = [new THREE.Vector3(...toVector(HOME.lat, HOME.lon)), ...regions.map(r => new THREE.Vector3(...toVector(r.lat, r.lon)))];
  const offsets = [HOME.offset, ...regions.map(r => r.offset)];
  const chips = Array.from(mount.querySelectorAll('[data-pin]'));
  const dots2d = Array.from(mount.querySelectorAll('[data-dot]'));
  const leaders = Array.from(mount.querySelectorAll('[data-leader]'));
  let width = 1, height = 1;
  const resize = () => {
    const box = mount.getBoundingClientRect();
    width = Math.max(1, box.width); height = Math.max(1, box.height);
    renderer.setSize(width, height, false); camera.aspect = width / height; camera.updateProjectionMatrix();
    dotScale.value = height * renderer.getPixelRatio() / (2 * Math.tan(camera.fov * Math.PI / 360));
  };
  const observer = new ResizeObserver(resize); observer.observe(mount); resize();

  let onScreen = true;
  const watcher = new IntersectionObserver(entries => {
    onScreen = entries[entries.length - 1]?.isIntersecting ?? true;
  }, { threshold: 0 });
  watcher.observe(mount);
  let documentVisible = !document.hidden;
  const visibility = () => { documentVisible = !document.hidden; };
  document.addEventListener('visibilitychange', visibility);

  let velocity = 0, dragging = false, lastX = 0, lastY = 0, pointer = null;
  const element = renderer.domElement;
  const down = event => { dragging = true; pointer = event.pointerId; lastX = event.clientX; lastY = event.clientY; element.setPointerCapture(pointer); };
  const move = event => { if (!dragging || event.pointerId !== pointer) return; const sideways=(event.clientX-lastX)/width; lastX=event.clientX; world.rotation.y+=sideways*3.4; velocity=sideways*0.34; const upwards=(event.clientY-lastY)/height; lastY=event.clientY; world.rotation.x=Math.min(1.05,Math.max(-1.05,world.rotation.x+upwards*2.6)); };
  const up = event => { if (event.pointerId !== pointer) return; dragging=false; pointer=null; element.releasePointerCapture(event.pointerId); };
  element.addEventListener('pointerdown', down); element.addEventListener('pointermove', move);
  element.addEventListener('pointerup', up); element.addEventListener('pointercancel', up);

  const projected = new THREE.Vector3(), normal = new THREE.Vector3(), camDirection = new THREE.Vector3();
  let clock = 0, frame = 0;
  const clamp01 = value => Math.min(1, Math.max(0, value));
  const smoothstep = value => value * value * (3 - 2 * value);
  const routeLeadIn = 0.18;
  const routeStagger = 0.045;
  const routeDuration = 1.05;
  const introDuration = routeLeadIn + Math.max(0, regions.length - 1) * routeStagger + routeDuration;
  const fadeDuration = 0.55;
  const fadeStart = routeLoopSeconds - fadeDuration;
  const routeProgress = (order, cycleClock) => {
    if (reduced) return 1;
    const elapsed = (cycleClock - routeLeadIn - order * routeStagger) / routeDuration;
    return 1 - Math.pow(1 - clamp01(elapsed), 3);
  };
  const tick = () => {
    frame = requestAnimationFrame(tick);
    if (!onScreen || !documentVisible) return;
    clock += 1/60;
    if (!dragging) { const idle=reduced||clock<introDuration?0:0.0016; velocity+=(idle-velocity)*0.035; world.rotation.y+=velocity; }
    if (!reduced) arcClocks.forEach((uniform,i)=>uniform.value=clock+i*0.37);
    const cycleClock=reduced?0:clock%routeLoopSeconds;
    const cycleVisibility=reduced?1:1-smoothstep(clamp01((cycleClock-fadeStart)/fadeDuration));
    arcReveals.forEach(reveal => {
      reveal.uniform.value=routeProgress(reveal.order,cycleClock);
      reveal.visibility.value=cycleVisibility;
    });
    renderer.render(scene,camera); renderCount += 1; camera.getWorldDirection(camDirection);
    anchors.forEach((anchor,i)=>{
      normal.copy(anchor).applyQuaternion(world.quaternion).normalize();
      const facing=normal.dot(camDirection)<-0.14;
      projected.copy(anchor).applyMatrix4(world.matrixWorld).project(camera);
      const x=(projected.x*0.5+0.5)*width, y=(-projected.y*0.5+0.5)*height, offset=offsets[i];
      const chip=chips[i], dot=dots2d[i], leader=leaders[i];
      const progress=i===0?1:arcReveals[i-1].uniform.value;
      const arrival=smoothstep(clamp01((progress-0.76)/0.24));
      const visibility=i===0?1:cycleVisibility;
      if(chip){chip.style.transform=`translate(calc(-50% + ${x+offset[0]}px),calc(-50% + ${y+offset[1]}px))`;chip.style.opacity=facing?String(arrival*visibility):'0';}
      if(dot){dot.setAttribute('x',String(x-3));dot.setAttribute('y',String(y-3));dot.style.opacity=facing?String(arrival*visibility):'0';}
      if(leader){leader.setAttribute('x1',String(x));leader.setAttribute('y1',String(y));leader.setAttribute('x2',String(x+offset[0]*arrival));leader.setAttribute('y2',String(y+offset[1]*arrival));leader.style.opacity=facing?String(arrival*visibility*0.86):'0';}
    });
    mount.dataset.ready = 'true';
  };
  frame = requestAnimationFrame(tick);

  teardown = () => {
    cancelAnimationFrame(frame);
    observer.disconnect();
    watcher.disconnect();
    document.removeEventListener('visibilitychange', visibility);
    element.removeEventListener('pointerdown', down);
    element.removeEventListener('pointermove', move);
    element.removeEventListener('pointerup', up);
    element.removeEventListener('pointercancel', up);
    land.dispose();
    body.geometry.dispose();
    body.material.dispose();
    dots.material.dispose();
    arcs.children.forEach(arc => { arc.geometry.dispose(); arc.material.dispose(); });
    renderer.dispose();
    renderer.forceContextLoss();
    element.remove();
    delete mount.dataset.ready;
    chips.forEach(chip => { chip.style.opacity = '0'; });
    dots2d.forEach(dot => { dot.style.opacity = '0'; });
    leaders.forEach(leader => { leader.style.opacity = '0'; });
  };
}

export function disposeGlobe(mount = null) {
  if (mount && activeMount && mount !== activeMount) return;
  activeGeneration += 1;
  if (teardown) {
    teardown();
    teardown = null;
  }
  activeMount = null;
}

export function globeDiagnostics() {
  return { active: teardown !== null, renders: renderCount };
}
"#)]
extern "C" {
    #[wasm_bindgen(js_name = initGlobe)]
    pub fn init_globe(mount: web_sys::HtmlElement);

    #[wasm_bindgen(js_name = disposeGlobe)]
    pub fn dispose_globe(mount: web_sys::HtmlElement);
}
