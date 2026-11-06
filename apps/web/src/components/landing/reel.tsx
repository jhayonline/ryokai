/**
 * What actually happens to a repository.
 *
 * Three panels that stack as you scroll, each one a stage rather than a customer.
 * The obvious thing to put here is a wall of client logos; Ryokai has no clients
 * yet, and a hosting company that invents some has nothing left to be trusted about.
 * So the reel shows the thing it can prove: build, run, sleep.
 */

import { Stroke } from "./marks.tsx";

const STAGES = [
  {
    stage: "Build",
    trace: "github app · per repository",
    title: "Your repo, read and built",
    tags: ["No Dockerfile", "Immutable release"],
    facts: [
      { term: "Detected", detail: "Next.js" },
      { term: "Build", detail: "54 seconds" },
      { term: "Output", detail: "release 0042" },
    ],
  },
  {
    stage: "Run",
    trace: "accra-1 · 3 replicas",
    title: "Live in Accra, and measured",
    tags: ["Streaming logs", "Five numbers"],
    facts: [
      { term: "Region", detail: "accra-1" },
      { term: "Latency", detail: "p95 47ms" },
      { term: "Logs kept", detail: "30 days" },
    ],
  },
  {
    stage: "Sleep",
    trace: "no requests for 14h",
    title: "Idle, and not billed for it",
    tags: ["Scale to zero", "Storage still charges"],
    facts: [
      { term: "Compute", detail: "₵0.00" },
      { term: "Storage", detail: "Charged" },
      { term: "Wake", detail: "Measured" },
    ],
  },
];

export function Reel() {
  return (
    <section
      id="work"
      className="rx-dark rx-screen rx-band"
      style={{ scrollMarginTop: "5rem" }}
    >
      <div className="rx-shell">
        <h2 className="rx-headline" style={{ marginBottom: "clamp(2rem, 4vw, 3.5rem)" }}>
          How a{" "}
          <span className="rx-stroke">
            deploy
            <Stroke />
          </span>{" "}
          goes
        </h2>
      </div>

      <Marquee />

      <div className="rx-shell" style={{ marginTop: "clamp(2.5rem, 5vw, 5rem)" }}>
        <div className="rx-reel">
          {STAGES.map((item, index) => (
            <article
              key={item.stage}
              className="rx-deploy"
              style={{ top: `calc(5.5rem + ${index * 2.2}rem)` }}
            >
              <div className="rx-deploy__plate">
                <span className="rx-preview__chip">{item.stage}</span>
                <span className="rx-deploy__ghost" aria-hidden="true">
                  {item.stage} {item.stage} {item.stage}
                </span>
                <span className="rx-deploy__mark">{item.stage}</span>
              </div>

              <div className="rx-deploy__panel">
                <p className="rx-label rx-deploy__meta">
                  Stage {String(index + 1).padStart(2, "0")} · {item.trace}
                </p>

                <h3 className="rx-deploy__title">{item.title}</h3>

                <div className="rx-deploy__tags">
                  {item.tags.map((tag) => (
                    <span key={tag} className="rx-tag">
                      {tag}
                    </span>
                  ))}
                </div>

                <dl className="rx-deploy__facts">
                  {item.facts.map((fact) => (
                    <div key={fact.term}>
                      <dt>{fact.term}</dt>
                      <dd>{fact.detail}</dd>
                    </div>
                  ))}
                </dl>
              </div>
            </article>
          ))}
        </div>
      </div>
    </section>
  );
}

/** The frameworks, going past. Duplicated once so the loop has something to loop to. */
function Marquee() {
  const names = [
    "Next.js",
    "Bun",
    "Django",
    "Rails",
    "Go",
    "Laravel",
    "FastAPI",
    "SvelteKit",
    "Astro",
    "Nuxt",
    "Phoenix",
    "Node",
  ];

  return (
    <div className="rx-marquee" aria-hidden="true">
      <div className="rx-marquee__track">
        {[...names, ...names].map((name, index) => (
          <span
            // The list is duplicated to make the loop seamless, so position is the
            // only identity a tile has.
            key={index}
            className={index % 5 === 3 ? "rx-chip rx-chip--inverse" : "rx-chip"}
          >
            {name}
          </span>
        ))}
      </div>
    </div>
  );
}
