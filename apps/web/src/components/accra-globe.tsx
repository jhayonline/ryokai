"use client";

import { useEffect, useRef } from "react";

declare global {
  interface Window { ENCOM?: { Globe: new (width: number, height: number, options: object) => Globe }; grid?: { tiles: unknown[] }; }
}
interface Globe { domElement: HTMLElement; init: (ready: () => void) => void; tick: () => void; addMarker: (lat: number, lon: number, label: string, connected?: boolean) => void; destroy?: () => void; }

function load(src: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const script = document.createElement("script"); script.src = src; script.async = false;
    script.onload = () => resolve(); script.onerror = () => reject(new Error(`Could not load ${src}`)); document.head.append(script);
  });
}

export function AccraGlobe() {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let frame = 0; let globe: Globe | undefined; let cancelled = false;
    const start = async () => {
      if (!window.ENCOM) { await load("/vendor/encom-globe/data.js"); await load("/vendor/encom-globe/grid.js"); await load("/vendor/encom-globe/encom-globe.min.js"); }
      if (cancelled || !host.current || !window.ENCOM || !window.grid) return;
      const { width, height } = host.current.getBoundingClientRect();
      globe = new window.ENCOM.Globe(width, height, { tiles: window.grid.tiles, baseColor: "#2f6b4f", markerColor: "#b9872b", pinColor: "#eef1ec", satelliteColor: "#3a4a6b", scale: 1.05, dayLength: 28000, introLinesDuration: 900, maxPins: 3, maxMarkers: 4, viewAngle: 0.18 });
      host.current.append(globe.domElement); globe.init(() => { globe?.addMarker(5.6037, -0.187, "Accra", true); globe?.addMarker(51.5072, -0.1276, "London", false); });
      const tick = () => { globe?.tick(); frame = requestAnimationFrame(tick); }; tick();
    };
    void start(); return () => { cancelled = true; cancelAnimationFrame(frame); globe?.destroy?.(); host.current?.replaceChildren(); };
  }, []);
  return <div ref={host} className="accra-globe" aria-hidden="true" />;
}
