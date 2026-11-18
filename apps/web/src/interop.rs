use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
const HOME = { lat: 5.6, lon: -0.19, offset: [-6, -46] };
const REGIONS = [
  { lat: 6.52, lon: 3.38, offset: [96, 40] },
  { lat: -1.29, lon: 36.82, offset: [84, 20] },
  { lat: -26.2, lon: 28.05, offset: [78, 50] },
  { lat: 51.5, lon: -0.13, offset: [-108, -26] },
  { lat: 50.11, lon: 8.68, offset: [88, -34] },
  { lat: 40.71, lon: -74.01, offset: [-112, -8] },
  { lat: -23.55, lon: -46.63, offset: [-110, 36] },
  { lat: 1.35, lon: 103.82, offset: [86, 30] },
];

let activeGeneration = 0;
let teardown = null;
let renderCount = 0;
let threeModule = null;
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

  const THREE = threeModule ??= await import('/vendor/three.module.min.js');
  if (generation !== activeGeneration || !mount.isConnected) return;
  const mask = new Uint8Array(await (await fetch('/assets/land-mask.bin')).arrayBuffer());
  if (generation !== activeGeneration || !mount.isConnected) return;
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
  world.rotation.y = -1.1;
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
  world.add(arcs);
  REGIONS.forEach((region, index) => {
    const from = home.clone();
    const to = new THREE.Vector3(...toVector(region.lat, region.lon));
    const angle = from.angleTo(to);
    const mid = from.clone().add(to).normalize().multiplyScalar(1.16 + angle / Math.PI * 0.72);
    const curve = new THREE.QuadraticBezierCurve3(from.clone().multiplyScalar(1.004), mid, to.clone().multiplyScalar(1.004));
    const uTime = { value: index * 0.37 };
    arcClocks.push(uTime);
    arcs.add(new THREE.Mesh(new THREE.TubeGeometry(curve, 96, 0.005, 5, false), new THREE.ShaderMaterial({
      transparent: true, depthWrite: false,
      uniforms: { uTime, uColour: { value: new THREE.Color('#b07a4a') } },
      vertexShader: `varying float vT;void main(){vT=uv.x;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.0);}`,
      fragmentShader: `uniform float uTime;uniform vec3 uColour;varying float vT;void main(){float ends=smoothstep(0.0,0.1,vT)*smoothstep(1.0,0.9,vT);float head=fract(uTime*0.16);float pulse=smoothstep(0.1,0.0,abs(fract(vT-head+0.5)-0.5));gl_FragColor=vec4(uColour,ends*(0.42+pulse*0.8));}`,
    })));
  });

  const anchors = [new THREE.Vector3(...toVector(HOME.lat, HOME.lon)), ...REGIONS.map(r => new THREE.Vector3(...toVector(r.lat, r.lon)))];
  const offsets = [HOME.offset, ...REGIONS.map(r => r.offset)];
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

  let velocity = 0.0016, dragging = false, lastX = 0, lastY = 0, pointer = null;
  const element = renderer.domElement;
  const down = event => { dragging = true; pointer = event.pointerId; lastX = event.clientX; lastY = event.clientY; element.setPointerCapture(pointer); };
  const move = event => { if (!dragging || event.pointerId !== pointer) return; const sideways=(event.clientX-lastX)/width; lastX=event.clientX; world.rotation.y+=sideways*3.4; velocity=sideways*0.34; const upwards=(event.clientY-lastY)/height; lastY=event.clientY; world.rotation.x=Math.min(1.05,Math.max(-1.05,world.rotation.x+upwards*2.6)); };
  const up = event => { if (event.pointerId !== pointer) return; dragging=false; pointer=null; element.releasePointerCapture(event.pointerId); };
  element.addEventListener('pointerdown', down); element.addEventListener('pointermove', move);
  element.addEventListener('pointerup', up); element.addEventListener('pointercancel', up);

  const projected = new THREE.Vector3(), normal = new THREE.Vector3(), camDirection = new THREE.Vector3();
  let clock = 0, frame = 0;
  const tick = () => {
    frame = requestAnimationFrame(tick);
    if (!onScreen || !documentVisible) return;
    clock += 1/60;
    if (!dragging) { const idle=reduced?0:0.0016; velocity+=(idle-velocity)*0.035; world.rotation.y+=velocity; }
    if (!reduced) arcClocks.forEach((uniform,i)=>uniform.value=clock+i*0.37);
    renderer.render(scene,camera); renderCount += 1; camera.getWorldDirection(camDirection);
    anchors.forEach((anchor,i)=>{
      normal.copy(anchor).applyQuaternion(world.quaternion).normalize();
      const facing=normal.dot(camDirection)<-0.14;
      projected.copy(anchor).applyMatrix4(world.matrixWorld).project(camera);
      const x=(projected.x*0.5+0.5)*width, y=(-projected.y*0.5+0.5)*height, offset=offsets[i];
      const chip=chips[i], dot=dots2d[i], leader=leaders[i];
      if(chip){chip.style.transform=`translate(calc(-50% + ${x+offset[0]}px),calc(-50% + ${y+offset[1]}px))`;chip.style.opacity=facing?'1':'0';}
      if(dot){dot.setAttribute('x',String(x-3));dot.setAttribute('y',String(y-3));dot.style.opacity=facing?'1':'0';}
      if(leader){leader.setAttribute('x1',String(x));leader.setAttribute('y1',String(y));leader.setAttribute('x2',String(x+offset[0]));leader.setAttribute('y2',String(y+offset[1]));leader.style.opacity=facing?'1':'0';}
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
