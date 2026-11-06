"use client";

/**
 * The hero globe.
 *
 * A point cloud of the world's landmasses — one square dot per cell of the
 * pre-rasterised land mask — wrapped around an unlit sphere that does the occluding.
 * Arcs leave Accra for every city traffic arrives from. Everything is drawn in one
 * WebGL pass; the chips and their leader lines are DOM and SVG on top, because type
 * rendered into a texture at this size looks like type rendered into a texture.
 *
 * three.js is loaded inside the effect rather than imported at the top of the module.
 * It is 600kB that nobody waiting on the headline should have to download first, and
 * keeping it out of the module graph also keeps it out of the server render.
 */

import { useEffect, useRef } from "react";
import type * as THREE from "three";
import {
  LAND_MASK_BASE64,
  LAND_MASK_HEIGHT,
  LAND_MASK_WIDTH,
} from "./land-mask.ts";
import { HOME, REGIONS } from "./regions.ts";

/** Dots sampled over the whole sphere; roughly a third of them land on land. */
const SAMPLES = 34_000;

/** How far from Accra the violet reach fades out, in radians of arc. */
const REACH_NEAR = 0.16;
const REACH_FAR = 0.56;

function decodeMask(): Uint8Array {
  const binary = atob(LAND_MASK_BASE64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

/** Latitude and longitude in degrees to a point on the unit sphere. */
function toVector(lat: number, lon: number): [number, number, number] {
  const phi = (90 - lat) * (Math.PI / 180);
  const theta = (lon + 180) * (Math.PI / 180);
  return [
    -Math.sin(phi) * Math.cos(theta),
    Math.cos(phi),
    Math.sin(phi) * Math.sin(theta),
  ];
}

export function Globe() {
  const host = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const mount = host.current;
    if (mount === null) return;

    let disposed = false;
    let frame = 0;
    const cleanups: (() => void)[] = [];

    void (async () => {
      const three = (await import("three")) as typeof THREE;
      if (disposed) return;

      const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

      const renderer = new three.WebGLRenderer({
        antialias: true,
        alpha: true,
        powerPreference: "high-performance",
      });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
      renderer.setClearAlpha(0);
      mount.appendChild(renderer.domElement);

      const scene = new three.Scene();

      // A long lens. The reference for this is a satellite photograph, not a
      // schoolroom globe, and perspective is what gives away the difference.
      const camera = new three.PerspectiveCamera(21, 1, 0.1, 100);
      camera.position.set(0, 0, 6.4);

      const world = new three.Group();
      world.rotation.x = 0.26;
      world.rotation.y = -1.1;
      scene.add(world);

      /* --- the body ------------------------------------------------------- */

      const body = new three.Mesh(
        new three.SphereGeometry(0.985, 96, 96),
        new three.ShaderMaterial({
          uniforms: {
            uCore: { value: new three.Color("#0b0b0f") },
            uRim: { value: new three.Color("#6c5ce7") },
          },
          vertexShader: `
            varying vec3 vNormal;
            varying vec3 vView;
            void main() {
              vec4 mv = modelViewMatrix * vec4(position, 1.0);
              vNormal = normalize(normalMatrix * normal);
              vView = normalize(-mv.xyz);
              gl_Position = projectionMatrix * mv;
            }
          `,
          fragmentShader: `
            uniform vec3 uCore;
            uniform vec3 uRim;
            varying vec3 vNormal;
            varying vec3 vView;
            void main() {
              float facing = max(dot(vNormal, vView), 0.0);
              // A soft key from over the viewer's left shoulder, so the sphere has a
              // terminator and does not read as a flat disc.
              float key = clamp(dot(vNormal, normalize(vec3(-0.45, 0.6, 0.65))), 0.0, 1.0);
              float rim = pow(1.0 - facing, 8.0);
              vec3 colour = uCore + vec3(0.05) * pow(key, 2.2) + uRim * rim * 0.6;
              gl_FragColor = vec4(colour, 1.0);
            }
          `,
        }),
      );
      world.add(body);

      /* --- the land ------------------------------------------------------- */

      const mask = decodeMask();
      const onLand = (lat: number, lon: number) => {
        const x = Math.min(
          LAND_MASK_WIDTH - 1,
          Math.floor(((lon + 180) / 360) * LAND_MASK_WIDTH),
        );
        const y = Math.min(
          LAND_MASK_HEIGHT - 1,
          Math.floor(((90 - lat) / 180) * LAND_MASK_HEIGHT),
        );
        const index = y * LAND_MASK_WIDTH + x;
        const byte = mask[index >> 3] ?? 0;
        return ((byte >> (index & 7)) & 1) === 1;
      };

      const home = new three.Vector3(...toVector(HOME.lat, HOME.lon));
      const positions: number[] = [];
      const reach: number[] = [];

      // Fibonacci sphere: the only sampling that puts dots an equal distance apart
      // everywhere, which is what stops the poles from caking up.
      const golden = Math.PI * (3 - Math.sqrt(5));
      const point = new three.Vector3();

      for (let i = 0; i < SAMPLES; i += 1) {
        const y = 1 - (i / (SAMPLES - 1)) * 2;
        const radius = Math.sqrt(Math.max(0, 1 - y * y));
        const theta = golden * i;
        const x = Math.cos(theta) * radius;
        const z = Math.sin(theta) * radius;

        const lat = Math.asin(y) * (180 / Math.PI);
        let lon = Math.atan2(z, -x) * (180 / Math.PI) - 180;
        if (lon < -180) lon += 360;
        if (!onLand(lat, lon)) continue;

        positions.push(x, y, z);

        point.set(x, y, z);
        const angle = point.angleTo(home);
        reach.push(
          1 - Math.min(1, Math.max(0, (angle - REACH_NEAR) / (REACH_FAR - REACH_NEAR))),
        );
      }

      const land = new three.BufferGeometry();
      land.setAttribute(
        "position",
        new three.Float32BufferAttribute(new Float32Array(positions), 3),
      );
      land.setAttribute(
        "aReach",
        new three.Float32BufferAttribute(new Float32Array(reach), 1),
      );

      const dotScale = { value: 1 };
      const dots = new three.Points(
        land,
        new three.ShaderMaterial({
          transparent: true,
          depthWrite: false,
          uniforms: {
            // World units, not pixels: a dot has to grow with the globe or the
            // land turns to soup on a large display and to gravel on a laptop.
            uSize: { value: 0.0105 },
            uScale: dotScale,
            uPlain: { value: new three.Color("#f1f1f6") },
            uReach: { value: new three.Color("#8b7af2") },
          },
          vertexShader: `
            attribute float aReach;
            uniform float uSize;
            uniform float uScale;
            varying float vReach;
            varying float vFacing;
            void main() {
              vec4 mv = modelViewMatrix * vec4(position, 1.0);
              vec3 n = normalize(normalMatrix * position);
              vFacing = clamp(dot(n, normalize(-mv.xyz)), 0.0, 1.0);
              vReach = aReach;
              // Dots shrink toward the limb. Without it the silhouette turns into a
              // solid ring and the sphere stops looking round.
              float taper = mix(0.45, 1.0, smoothstep(0.0, 0.55, vFacing));
              gl_PointSize = uSize * uScale * taper / -mv.z;
              gl_Position = projectionMatrix * mv;
            }
          `,
          fragmentShader: `
            uniform vec3 uPlain;
            uniform vec3 uReach;
            varying float vReach;
            varying float vFacing;
            void main() {
              float alpha = smoothstep(0.0, 0.3, vFacing) * mix(0.88, 1.0, vReach);
              gl_FragColor = vec4(mix(uPlain, uReach, vReach), alpha);
            }
          `,
        }),
      );
      world.add(dots);

      /* --- the arcs ------------------------------------------------------- */

      const arcs = new three.Group();
      world.add(arcs);

      const arcClocks: { value: number }[] = [];

      REGIONS.forEach((region, index) => {
        const from = home.clone();
        const to = new three.Vector3(...toVector(region.lat, region.lon));
        const angle = from.angleTo(to);

        // The further apart two cities are, the higher the arc has to go to read as
        // a path over a sphere rather than a chord through it.
        const lift = 1 + 0.16 + (angle / Math.PI) * 0.72;
        const mid = from.clone().add(to).normalize().multiplyScalar(lift);

        const curve = new three.QuadraticBezierCurve3(
          from.clone().multiplyScalar(1.004),
          mid,
          to.clone().multiplyScalar(1.004),
        );

        const uTime = { value: index * 0.37 };
        arcClocks.push(uTime);

        const material = new three.ShaderMaterial({
          transparent: true,
          depthWrite: false,
          uniforms: {
            uTime,
            uColour: { value: new three.Color("#7f6df0") },
          },
          vertexShader: `
            varying float vT;
            void main() {
              vT = uv.x;
              gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
            }
          `,
          fragmentShader: `
            uniform float uTime;
            uniform vec3 uColour;
            varying float vT;
            void main() {
              // Taper both ends so an arc grows out of the ground rather than
              // starting abruptly in mid-air.
              float ends = smoothstep(0.0, 0.1, vT) * smoothstep(1.0, 0.9, vT);
              float head = fract(uTime * 0.16);
              float pulse = smoothstep(0.1, 0.0, abs(fract(vT - head + 0.5) - 0.5));
              gl_FragColor = vec4(uColour, ends * (0.42 + pulse * 0.8));
            }
          `,
        });
        arcs.add(
          new three.Mesh(
            new three.TubeGeometry(curve, 96, 0.005, 5, false),
            material,
          ),
        );
      });

      /* --- markers -------------------------------------------------------- */

      const anchors = [
        new three.Vector3(...toVector(HOME.lat, HOME.lon)),
        ...REGIONS.map((r) => new three.Vector3(...toVector(r.lat, r.lon))),
      ];

      /* --- behaviour ------------------------------------------------------ */

      let width = 0;
      let height = 0;

      const resize = () => {
        const box = mount.getBoundingClientRect();
        width = Math.max(1, box.width);
        height = Math.max(1, box.height);
        renderer.setSize(width, height, false);
        camera.aspect = width / height;
        camera.updateProjectionMatrix();
        // Point size comes out of the vertex shader in device pixels, so it has to
        // be told how big the stage is or the dots stay put while the globe grows.
        dotScale.value =
          (height * renderer.getPixelRatio()) /
          (2 * Math.tan((camera.fov * Math.PI) / 360));
      };

      const observer = new ResizeObserver(resize);
      observer.observe(mount);
      resize();
      cleanups.push(() => observer.disconnect());

      /*
        * Nothing is drawn while the globe is off the screen.
        *
        * Ten thousand points and eight tubes every frame for the whole length of the
        * page is a laptop fan spinning over a sphere nobody is looking at, and on a
        * machine without much GPU it is also frame budget the rest of the page needs
        * — the pinned section downstream reads its position in a rAF of its own.
        */
      let onScreen = true;
      const watcher = new IntersectionObserver(
        (entries) => {
          onScreen = entries[entries.length - 1]?.isIntersecting ?? true;
        },
        { threshold: 0 },
      );
      watcher.observe(mount);
      cleanups.push(() => watcher.disconnect());

      let velocity = 0.0016;
      let dragging = false;
      let lastX = 0;
      let lastY = 0;
      let pointer: number | null = null;

      /*
       * How far the globe can be tipped.
       *
       * Short of the poles on purpose: past about sixty degrees you are looking at
       * the top of a sphere, the arcs read as scribble and there is nothing up there
       * to see. Stopping before that is also what keeps the drag from feeling like
       * it has lost its horizon.
       */
      const TIP = 1.05;

      const element = renderer.domElement;

      const down = (event: PointerEvent) => {
        dragging = true;
        pointer = event.pointerId;
        lastX = event.clientX;
        lastY = event.clientY;
        element.setPointerCapture(event.pointerId);
      };

      const move = (event: PointerEvent) => {
        if (!dragging || event.pointerId !== pointer) return;

        const sideways = (event.clientX - lastX) / Math.max(width, 1);
        lastX = event.clientX;
        world.rotation.y += sideways * 3.4;
        // Only the spin around the axis carries momentum. A globe that keeps
        // tipping after you let go of it is a globe that has come off its stand.
        velocity = sideways * 0.34;

        const upwards = (event.clientY - lastY) / Math.max(height, 1);
        lastY = event.clientY;
        world.rotation.x = Math.min(
          TIP,
          Math.max(-TIP, world.rotation.x + upwards * 2.6),
        );
      };

      const up = (event: PointerEvent) => {
        if (event.pointerId !== pointer) return;
        dragging = false;
        pointer = null;
        element.releasePointerCapture(event.pointerId);
      };

      element.addEventListener("pointerdown", down);
      element.addEventListener("pointermove", move);
      element.addEventListener("pointerup", up);
      element.addEventListener("pointercancel", up);
      cleanups.push(() => {
        element.removeEventListener("pointerdown", down);
        element.removeEventListener("pointermove", move);
        element.removeEventListener("pointerup", up);
        element.removeEventListener("pointercancel", up);
      });

      const projected = new three.Vector3();
      const normal = new three.Vector3();
      const camDirection = new three.Vector3();

      const chips = Array.from(
        mount.querySelectorAll<HTMLElement>("[data-pin]"),
      );
      const dots2d = Array.from(mount.querySelectorAll<SVGRectElement>("[data-dot]"));
      const leaders = Array.from(mount.querySelectorAll<SVGLineElement>("[data-leader]"));
      const offsets = [HOME.offset, ...REGIONS.map((region) => region.offset)];

      let clock = 0;

      const tick = () => {
        frame = requestAnimationFrame(tick);
        if (!onScreen) return;

        clock += 1 / 60;

        if (!dragging) {
          // Ease back to the idle drift after a throw, so letting go of the globe
          // feels like letting go of something with mass. Someone who has asked for
          // less motion gets no drift at all, and a globe that only moves when they
          // move it.
          const idle = reduced ? 0 : 0.0016;
          velocity += (idle - velocity) * 0.035;
          world.rotation.y += velocity;
        }

        if (!reduced) {
          for (let i = 0; i < arcClocks.length; i += 1) {
            const uniform = arcClocks[i];
            if (uniform !== undefined) uniform.value = clock + i * 0.37;
          }
        }

        renderer.render(scene, camera);

        camera.getWorldDirection(camDirection);

        for (let i = 0; i < anchors.length; i += 1) {
          const anchor = anchors[i];
          const offset = offsets[i];
          if (anchor === undefined || offset === undefined) continue;

          normal.copy(anchor).applyQuaternion(world.quaternion).normalize();
          // A marker on the far side of the globe is behind an opaque sphere, so its
          // chip has to go with it.
          const facing = normal.dot(camDirection) < -0.14;

          projected.copy(anchor).applyMatrix4(world.matrixWorld).project(camera);
          const x = (projected.x * 0.5 + 0.5) * width;
          const y = (-projected.y * 0.5 + 0.5) * height;

          const chip = chips[i];
          if (chip !== undefined) {
            chip.style.transform = `translate(calc(-50% + ${x + offset[0]}px), calc(-50% + ${y + offset[1]}px))`;
            chip.style.opacity = facing ? "1" : "0";
          }

          const dot = dots2d[i];
          if (dot !== undefined) {
            dot.setAttribute("x", String(x - 3));
            dot.setAttribute("y", String(y - 3));
            dot.style.opacity = facing ? "1" : "0";
          }

          const leader = leaders[i];
          if (leader !== undefined) {
            leader.setAttribute("x1", String(x));
            leader.setAttribute("y1", String(y));
            leader.setAttribute("x2", String(x + offset[0]));
            leader.setAttribute("y2", String(y + offset[1]));
            leader.style.opacity = facing ? "1" : "0";
          }
        }
      };

      frame = requestAnimationFrame(tick);

      cleanups.push(() => {
        cancelAnimationFrame(frame);
        renderer.dispose();
        land.dispose();
        body.geometry.dispose();
        (body.material as THREE.Material).dispose();
        (dots.material as THREE.Material).dispose();
        for (const arc of arcs.children) {
          (arc as THREE.Mesh).geometry.dispose();
          ((arc as THREE.Mesh).material as THREE.Material).dispose();
        }
        element.remove();
      });
    })();

    return () => {
      disposed = true;
      for (const cleanup of cleanups) cleanup();
    };
  }, []);

  const all = [HOME, ...REGIONS];

  return (
    <div className="rx-globe" ref={host}>
      <svg className="rx-globe__overlay" aria-hidden="true">
        {all.map((place, index) => (
          <line
            key={place.mark}
            data-leader=""
            stroke="rgba(255,255,255,0.3)"
            strokeWidth="1"
            style={{ opacity: 0 }}
            // The home marker's chip sits on top of it; a leader line would only
            // draw a tick out from under the label.
            visibility={index === 0 ? "hidden" : undefined}
          />
        ))}
        {all.map((place, index) => (
          <rect
            key={place.mark}
            data-dot=""
            width="6"
            height="6"
            fill={index === 0 ? "#ffffff" : "#8b7af2"}
            style={{ opacity: 0 }}
          />
        ))}
      </svg>

      <span className="rx-pin rx-pin--home" data-pin="" style={{ opacity: 0 }}>
        <span className="rx-pin__mark">{HOME.mark}</span>
        <span className="rx-pin__code">{HOME.detail}</span>
      </span>

      {REGIONS.map((region) => (
        <span key={region.mark} className="rx-pin" data-pin="" style={{ opacity: 0 }}>
          <span className="rx-pin__mark">{region.mark}</span>
          <span className="rx-pin__code">{region.country}</span>
        </span>
      ))}
    </div>
  );
}
