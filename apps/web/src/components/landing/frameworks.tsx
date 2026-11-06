"use client";

/**
 * What Ryokai knows how to build.
 *
 * A register rather than a logo wall. Twelve frameworks, each with the file that
 * gives it away and the command it starts with — which is the only thing a developer
 * actually wants to check before signing up, and the thing a row of grey logos never
 * tells them. Selecting a row changes the plate beside it.
 */

import Link from "next/link";
import { useState } from "react";
import { Arrow, Stroke } from "./marks.tsx";

interface Framework {
  readonly name: string;
  readonly note: string;
  /** The language, which is what the eye is sorting this list by. */
  readonly tag: string;
  readonly family: string;
  readonly detected: string;
  readonly starts: string;
}

const FRAMEWORKS: readonly [Framework, ...Framework[]] = [
  {
    name: "Next.js",
    tag: "JS",
    note: "App Router · Pages Router",
    family: "JavaScript · server rendered",
    detected: "next.config.ts",
    starts: "next start",
  },
  {
    name: "Bun",
    tag: "JS",
    note: "Bun.serve · Elysia · Hono",
    family: "JavaScript · runtime",
    detected: "bun.lock",
    starts: "bun run start",
  },
  {
    name: "Node",
    tag: "JS",
    note: "Express · Fastify · Nest",
    family: "JavaScript · server",
    detected: "package.json",
    starts: "npm start",
  },
  {
    name: "Django",
    tag: "PY",
    note: "Gunicorn · ASGI · Celery",
    family: "Python · server rendered",
    detected: "manage.py",
    starts: "gunicorn wsgi",
  },
  {
    name: "FastAPI",
    tag: "PY",
    note: "Uvicorn · ASGI",
    family: "Python · API",
    detected: "pyproject.toml",
    starts: "uvicorn main:app",
  },
  {
    name: "Rails",
    tag: "RB",
    note: "Puma · Sidekiq",
    family: "Ruby · server rendered",
    detected: "Gemfile",
    starts: "rails server",
  },
  {
    name: "Laravel",
    tag: "PHP",
    note: "Octane · Horizon",
    family: "PHP · server rendered",
    detected: "artisan",
    starts: "php artisan serve",
  },
  {
    name: "Go",
    tag: "GO",
    note: "net/http · Chi · Echo",
    family: "Go · compiled binary",
    detected: "go.mod",
    starts: "./server",
  },
  {
    name: "SvelteKit",
    tag: "JS",
    note: "adapter-node",
    family: "JavaScript · server rendered",
    detected: "svelte.config.js",
    starts: "node build",
  },
  {
    name: "Astro",
    tag: "JS",
    note: "SSR · hybrid output",
    family: "JavaScript · server rendered",
    detected: "astro.config.mjs",
    starts: "node dist/server",
  },
  {
    name: "Nuxt",
    tag: "JS",
    note: "Nitro · node-server",
    family: "JavaScript · server rendered",
    detected: "nuxt.config.ts",
    starts: "node .output/server",
  },
  {
    name: "Phoenix",
    tag: "EX",
    note: "Elixir releases",
    family: "Elixir · server rendered",
    detected: "mix.exs",
    starts: "bin/server",
  },
];

export function Frameworks() {
  const [selected, setSelected] = useState(0);
  const framework = FRAMEWORKS[selected] ?? FRAMEWORKS[0];

  return (
    <section id="stacks" className="rx-light rx-band" style={{ scrollMarginTop: "5rem" }}>
      <div className="rx-shell">
        <div className="rx-register">
          <div>
            <h2 className="rx-headline">
              <span className="rx-stroke">
                Frameworks
                <Stroke />
              </span>{" "}
              we
              <br />
              build for you
            </h2>

            <dl className="rx-figures">
              <div>
                <dt>12</dt>
                <dd>Detected on sight</dd>
              </div>
              <div>
                <dt>₵0.00</dt>
                <dd>Idle compute</dd>
              </div>
              <div>
                <dt>30</dt>
                <dd>Days of logs</dd>
              </div>
            </dl>

            <ul className="rx-rows" role="listbox" aria-label="Frameworks Ryokai builds">
              {FRAMEWORKS.map((entry, index) => (
                <li key={entry.name}>
                  <button
                    type="button"
                    role="option"
                    className="rx-row"
                    aria-selected={index === selected}
                    onClick={() => setSelected(index)}
                    onMouseEnter={() => setSelected(index)}
                  >
                    <span className="rx-row__index">
                      {String(index + 1).padStart(2, "0")}
                    </span>
                    <span className="rx-row__mark">{entry.tag}</span>
                    <span>
                      <span className="rx-row__name">{entry.name}</span>
                      <span className="rx-row__note">{entry.note}</span>
                    </span>
                    <span className="rx-row__go">
                      <Arrow />
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </div>

          <div className="rx-preview">
            <div className="rx-preview__bed">
              <span className="rx-preview__chip">{framework.family}</span>
              <span className="rx-preview__mark">{framework.name}</span>
            </div>

            <div className="rx-preview__body">
              <p className="rx-label rx-preview__eyebrow">Builds with</p>
              <p className="rx-preview__name">{framework.name}</p>

              <dl className="rx-preview__facts">
                <div>
                  <dt>Detected from</dt>
                  <dd className="is-accent">{framework.detected}</dd>
                </div>
                <div>
                  <dt>Starts with</dt>
                  <dd>{framework.starts}</dd>
                </div>
              </dl>

              <Link className="rx-btn" href="/sign-up">
                Deploy a {framework.name} app
                <Arrow />
              </Link>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
