use std::{fs, path::Path, process::Command};

use anyhow::{Context, Result, bail};

pub fn run(repo: &Path) -> Result<()> {
    let generated = repo.join("target/ryokai-ui");
    let evidence = repo.join("target/ui-evidence/hero");
    fs::create_dir_all(&generated)?;
    fs::create_dir_all(&evidence)?;
    let script = generated.join("hero-browser-check.mjs");
    fs::write(&script, SCRIPT)?;
    let status = Command::new("node")
        .arg(&script)
        .arg(&evidence)
        .status()
        .context("run the generated Hero browser check")?;
    if !status.success() {
        bail!("Hero browser check exited with {status}");
    }
    Ok(())
}

const SCRIPT: &str = r###"
import fs from "node:fs/promises";
import { spawnSync } from "node:child_process";

const evidence = process.argv[2];
const pages = await (await fetch("http://127.0.0.1:9223/json/list")).json();
const page = pages.find(candidate => candidate.type === "page");
if (!page) throw new Error("Chromium CDP is not available on port 9223");
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.addEventListener("open", resolve, { once: true });
  socket.addEventListener("error", reject, { once: true });
});
let sequence = 0;
const pending = new Map();
let errors = [];
socket.addEventListener("message", event => {
  const message = JSON.parse(event.data);
  if (message.id && pending.has(message.id)) {
    const request = pending.get(message.id);
    pending.delete(message.id);
    message.error ? request.reject(new Error(message.error.message)) : request.resolve(message.result);
  }
  if (message.method === "Runtime.exceptionThrown") errors.push("exception");
  if (message.method === "Log.entryAdded" && message.params.entry.level === "error") errors.push("log-error");
});
const send = (method, params = {}) => {
  const id = ++sequence;
  socket.send(JSON.stringify({ id, method, params }));
  return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
};
const sleep = milliseconds => new Promise(resolve => setTimeout(resolve, milliseconds));
const assert = (condition, message) => { if (!condition) throw new Error(message); };
await send("Page.enable");
await send("Runtime.enable");
await send("Log.enable");
await send("Page.addScriptToEvaluateOnNewDocument", { source: `
  HTMLCanvasElement.prototype.setPointerCapture = function() {};
  HTMLCanvasElement.prototype.releasePointerCapture = function() {};
  new MutationObserver((records, observer) => {
    const canvas = document.querySelector('.rx-globe canvas');
    if (!canvas) return;
    const event = type => new PointerEvent(type, { bubbles: true, pointerId: 918, clientX: 120, clientY: 120 });
    canvas.dispatchEvent(event('pointerdown'));
    canvas.dispatchEvent(event('pointermove'));
    canvas.dispatchEvent(event('pointerup'));
    observer.disconnect();
  }).observe(document, { childList: true, subtree: true });
` });

async function inspect(origin, viewport, name) {
  errors = [];
  await send("Emulation.setDeviceMetricsOverride", { width: viewport[0], height: viewport[1], deviceScaleFactor: 1, mobile: viewport[0] < 620 });
  await send("Emulation.setEmulatedMedia", { media: "screen", features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await send("Page.navigate", { url: origin });
  await sleep(2400);
  await send("Runtime.evaluate", { expression: "document.querySelector('nextjs-portal')?.remove()" });
  const result = await send("Runtime.evaluate", {
    expression: `(async()=>{await document.fonts.ready;const q=s=>document.querySelector(s);const r=s=>{const b=q(s).getBoundingClientRect();return [Math.round(b.x),Math.round(b.y),Math.round(b.width),Math.round(b.height)]};return JSON.stringify({capture:[document.documentElement.clientWidth,innerHeight],hero:r('.rx-hero'),grid:r('.rx-hero__grid'),copy:r('.rx-hero__copy'),heading:r('.rx-hero__display'),stage:r('.rx-hero__stage'),primary:r('.rx-btn'),underline:q('.rx-counter').textContent,canvas:q('.rx-globe').querySelectorAll('canvas').length,pins:q('.rx-globe').querySelectorAll('[data-pin]').length,ready:q('[data-globe-host]')?.dataset.ready??null,fallback:!!q('.rx-globe__fallback')})})()`,
    awaitPromise: true,
    returnByValue: true,
  });
  const state = JSON.parse(result.result.value);
  const screenshot = await send("Page.captureScreenshot", { format: "png", fromSurface: true, clip: { x: 0, y: 0, width: state.capture[0], height: state.capture[1], scale: 1 } });
  const path = `${evidence}/${name}.png`;
  await fs.writeFile(path, Buffer.from(screenshot.data, "base64"));
  return { state, errors: [...errors], path };
}

const viewports = [[1440,1000],[1280,800],[768,1024],[390,844],[360,800]];
const report = { thresholds: { affectedPixels: 0.0005, maxChannelDelta: 2 / 255 }, viewports: [], lifecycle: null, normalMotion: null };
for (const viewport of viewports) {
  const label = viewport.join("x");
  const next = await inspect("http://127.0.0.1:3010", viewport, `next-${label}`);
  const leptos = await inspect("http://127.0.0.1:3001", viewport, `leptos-${label}`);
  for (const field of ["hero","grid","copy","heading","stage","primary","underline"]) {
    assert(JSON.stringify(next.state[field]) === JSON.stringify(leptos.state[field]), `${label}: ${field} geometry/content differs`);
  }
  assert(next.errors.length === 0 && leptos.errors.length === 0, `${label}: browser console error`);
  assert(leptos.state.canvas === 1 && leptos.state.pins === 9 && leptos.state.ready === "true", `${label}: Leptos globe did not hydrate`);
  assert(!leptos.state.fallback, `${label}: non-reference globe fallback rendered`);
  const affectedResult = spawnSync("compare", ["-metric", "AE", next.path, leptos.path, `${evidence}/diff-${label}.png`], { encoding: "utf8" });
  const peakResult = spawnSync("compare", ["-metric", "PAE", next.path, leptos.path, "null:"], { encoding: "utf8" });
  const parseNormalized = result => { const metric = `${result.stdout}${result.stderr}`.trim(); return Number(metric.match(/\(([0-9.]+)\)/)?.[1] ?? metric); };
  const affectedPixels = parseNormalized(affectedResult);
  const maxChannelDelta = parseNormalized(peakResult);
  assert(Number.isFinite(affectedPixels) && affectedPixels <= report.thresholds.affectedPixels, `${label}: affected-pixel ratio ${affectedPixels} exceeds ${report.thresholds.affectedPixels}`);
  assert(Number.isFinite(maxChannelDelta) && maxChannelDelta <= report.thresholds.maxChannelDelta, `${label}: channel delta ${maxChannelDelta} exceeds ${report.thresholds.maxChannelDelta}`);
  report.viewports.push({ viewport, geometry: leptos.state, affectedPixels, maxChannelDelta });
}

errors = [];
await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 1000, deviceScaleFactor: 1, mobile: false });
await send("Emulation.setEmulatedMedia", { media: "screen", features: [] });
await send("Page.navigate", { url: "http://127.0.0.1:3001" });
await sleep(2200);
const normal = await send("Runtime.evaluate", { expression: `JSON.stringify({reduced:matchMedia('(prefers-reduced-motion: reduce)').matches,ready:document.querySelector('[data-globe-host]')?.dataset.ready,canvas:document.querySelectorAll('[data-globe-host] canvas').length})`, returnByValue: true });
report.normalMotion = { ...JSON.parse(normal.result.value), errors: [...errors] };
assert(!report.normalMotion.reduced && report.normalMotion.ready === "true" && report.normalMotion.canvas === 1 && errors.length === 0, "normal-motion hydration failed");

const lifecycle = await send("Runtime.evaluate", {
  expression: `(async()=>{const sleep=n=>new Promise(r=>setTimeout(r,n));const resource=performance.getEntriesByType('resource').map(e=>e.name).find(n=>n.includes('/snippets/')&&n.endsWith('/inline0.js'));const module=await import(resource);const host=document.querySelector('[data-globe-host]');const before=module.globeDiagnostics();host.style.transform='translateY(2000px)';await sleep(350);const pausedAt=module.globeDiagnostics().renders;await sleep(500);const pausedAfter=module.globeDiagnostics().renders;host.style.transform='';module.disposeGlobe();const disposed={...module.globeDiagnostics(),canvas:host.querySelectorAll('canvas').length,ready:host.dataset.ready??null};await module.initGlobe();await sleep(350);const restarted={...module.globeDiagnostics(),canvas:host.querySelectorAll('canvas').length,ready:host.dataset.ready??null};return JSON.stringify({before,pausedAt,pausedAfter,disposed,restarted})})()`,
  awaitPromise: true,
  returnByValue: true,
});
report.lifecycle = JSON.parse(lifecycle.result.value);
assert(report.lifecycle.pausedAt === report.lifecycle.pausedAfter, "off-screen globe kept rendering");
assert(!report.lifecycle.disposed.active && report.lifecycle.disposed.canvas === 0 && report.lifecycle.disposed.ready === null, "globe disposal failed");
assert(report.lifecycle.restarted.active && report.lifecycle.restarted.canvas === 1 && report.lifecycle.restarted.ready === "true", "globe restart failed");
await fs.writeFile(`${evidence}/report.json`, `${JSON.stringify(report, null, 2)}\n`);
console.log(`Hero browser parity passed at ${viewports.length} viewports; report: ${evidence}/report.json`);
socket.close();
"###;
