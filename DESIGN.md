# Ryokai design context

## Intent

Ryokai is a Ghanaian application-hosting platform for independent developers and
small product teams. Its public landing page has one job: make deployment feel
immediate, local, and financially legible before a visitor creates an account.

## Visual direction

**Name:** Two rooms and one accent.

The page alternates between a dark room and a light one, and never between. The
dark room (`#121214`, dot-screened like a newsprint halftone) is where the machine
talks — the globe, the deploy reel, the brief form. The light room (`#f7f7f8`) is
where a person does — the framework register, the argument, the reasons. The
floating nav is a sheet of frosted glass rather than a bar with a colour, so it
picks up whichever room it is currently over, and it takes the light footer's
side without anyone having to write that rule.

The memorable element is the hero globe: a point cloud of the world's landmasses,
one square dot per cell of a pre-rasterised land mask, wrapped around an unlit
sphere that does the occluding, with arcs leaving Accra for every city traffic
arrives from. It is the only thing on the page a visitor can take hold of, and that
is the point — "close to your users" is a claim until you spin it round and find
Accra lit up.

One accent, roasted coffee, and it only ever means *this is the live one*: the
region on the globe, the selected framework, the primary action, the footer's
signature.

## Tokens

The public tokens live in `apps/web/assets/globals.tailwind` under `.rx-page`.

| Token | Value | Role |
| --- | --- | --- |
| `--rx-void` | `#121214` | The dark room |
| `--rx-void-deep` | `#0a0a0c` | Cards and plates inside it |
| `--rx-panel` | `#2b2b2f` | The bed a framework's name sits on |
| `--rx-paper` | `#f7f7f8` | The light room |
| `--rx-coffee` | `#6f4e37` | Live, selected, primary. Carries white text. |
| `--rx-coffee-lift` | `#b07a4a` | The crema: the drawn stroke, and accents on dark |
| `--rx-coffee-bright` | `#d2a06f` | High-visibility route and leader linework on dark surfaces |
| `--rx-coffee-deep` | `#513726` | Pressed, under the fill |

The console keeps its own set in `apps/web/assets/globals.tailwind` under `@theme`:
cedi green for running and credited, amber for metered-while-asleep. Those two
systems share the three typefaces and nothing else, on purpose — a marketing page
and an instrument panel want different things from colour.

## Type

| Face | Job |
| --- | --- |
| Archivo 800/900 | Headlines, wordmarks, framework names. Never below 24px. |
| Inter | Running prose, form fields, table bodies. |
| JetBrains Mono | Region codes, build traces, field labels, buttons, the lowercase half of the hero headline — anything the machine knows rather than the marketing department. |

## Layout contracts

- A section commits to one room. `.rx-dark` or `.rx-light`, never a gradient
  between them.
- The drawn stroke (`.rx-stroke`) goes under the one word in a heading that carries
  the sentence, once per section and never twice. It is the only hand-made mark on
  the page.
- Every figure quoted to a visitor is read from the table the meter charges from
  (`lib/money.ts`) or the one the warden measures into (`server/sleep.ts`). The
  landing page holds no hard-coded prices and no hard-coded latencies.
- No invented customers. There are none yet, so the deploy reel shows the three
  stages of a deploy and the marquee shows frameworks.
- Tab panels are all rendered and the closed ones are `hidden`, so a reader without
  JavaScript and anything indexing the page still sees every exhibit.
- Reduced motion stops the globe's drift, the marquee and the stroke animation; the
  word-by-word reveal resolves to fully lit.

## Runtime mapping

`apps/web/src/ui/landing/mod.rs` composes the public surface from Rust Leptos
components. The pre-rasterised land mask and vendored Three.js interop bundle live
under `apps/web/public`. Workspace pages keep the console tokens and control semantics
in `assets/globals.tailwind`.
