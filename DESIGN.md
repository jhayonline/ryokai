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
- The build log on the landing page is a real one, photographed in the console at two
  sizes. Retake it when the console's log changes, and never draw one or make one up.
- The landing page says only what Ryokai does now (`tests/hero.rs`).
- Every figure quoted to a visitor is read from the table the meter charges from
  (`lib/money.ts`) or the one the warden measures into (`server/sleep.ts`). The
  landing page holds no hard-coded prices and no hard-coded latencies.
- No invented customers. There are none yet, so the deploy reel shows the three
  stages of a deploy and the marquee shows frameworks.
- Tab panels are all rendered and the closed ones are `hidden`, so a reader without
  JavaScript and anything indexing the page still sees every exhibit.
- Reduced motion stops the globe's drift, the marquee and the stroke animation; the
  word-by-word reveal resolves to fully lit.

## The console

**Name:** The dark room, lived in.

The console is where the machine talks to you, so it is the landing page's dark room:
a near-black frame (`#0a0a0c`) holds the navigation and the top bar, and the work
sits on one inset panel (`#121214`) with a hairline edge and a 1rem radius. Depth is
that one step in value plus hairlines; cards do not float on shadows.

Every console page reads colour from the semantic tokens (`paper`, `ink`, `rule`,
`cedi`, `fail`, `work`, `charge`), redefined inside `.console` in
`assets/globals.tailwind`. A page needing a new colour needs a new token, never a hex
value in a component.

| Token | Dark value | Role |
| --- | --- | --- |
| frame | `#0a0a0c` | Sidebar and top bar |
| panel | `#121214` | Where the work is |
| `paper` | `#18181c` | Rows, plates, cards on the panel |
| `paper-deep` | `#1e1e23` | Hover, wells |
| `rule` / `rule-soft` | `#2a2a31` / `#212127` | Hairlines |
| `ink` / `ink-soft` / `ink-faint` | `#ededf0` / `#a6a6b0` / `#85858f` | Text; the faintest is 4.5:1 on every surface |
| `cedi` | `#4fc48c` | Live, running |
| `fail` | `#f2766f` | Failed |
| `work` | `#a3b1d1` | In progress |
| `charge` | `#e5a652` | Charged while asleep |
| `field` | `#70707c` | The edge of anything to type in or choose; 3:1 on every surface |

Coffee stays the one accent: the primary button (`--rx-coffee` fill), the current
navigation item's edge and icon and every focus ring (`--rx-coffee-bright`).

Rules the console keeps:

- The overview opens with the greeting and the small globe, in one short box. Whether
  the apps are working comes straight after it, then what needs attention, then one row
  per app. Nothing else goes above the status except the balance warning.
- A low or paused balance is said at the top of every page. It says to top up only to
  someone who can, and only when that would help. The words are made in `balance.rs`,
  and whether to warn is the treasury's decision.
- Changing which version is live is always confirmed, in a `<details>`, which opens
  while the app is still downloading. It shows both versions and says first that data is not
  brought back, or that it can be changed. How new a version is comes from when its
  code was built, never from its number (`versions.rs`). One stopped for breaking what
  is live has no button, only a link to why.
- A list says what happened to a deployment in the same words (`Happened`), never
  `live`, `superseded` or where the environment was set. Only the cause of a failure is
  shown, and it is made plain in `app_state.rs`, so that older failures read the same.
- Usage and Billing explain charging with the same sentence (`CHARGED`). What is charged
  is listed from the meter's rates, so something it does not charge for is not listed. A
  sleeping or paused app says both that compute is not charged and that databases are.
- A form that stays open while its page refreshes is made once, so that nothing typed
  in it is lost.
- A failed payment offers to pay again only if it was not paid. Prices come from the
  meter's price list (`services/prices.rs`), never from a number written in the page.
- What is live and what happened to the latest deploy are always shown apart, so a
  failed deploy never makes a working app look broken. The words are made in one place,
  `app_state.rs`. Colour only ever repeats them: `cedi` running, `fail` not running or
  failed, `work` in progress, `charge` not confirmed.
- A failed deployment says what it means for the app, then what went wrong, then what to
  do. It offers only what can help, and never a rollback when what is live was not
  affected.
- Below 64rem the sidebar becomes a menu in the top bar. The bar's menus are `<details>`
  that share a name, so they open while the app is still downloading and only one stays
  open. A menu always fits the screen, and scrolls inside itself if it is long.
- No page scrolls sideways, down to 320px. Only output that cannot wrap may scroll
  inside its own box. Below 40rem rows stack, deploy steps run down the page, and tabs
  sit three to a row. Nothing needed for a fix is hidden: a name wraps (`clip`), and a
  commit message in a list shows two lines (`clip--two`).
- On a touch screen, buttons, fields, tabs and links that stand alone are at least 44px
  tall, and text in fields is at least 16px so that an iPhone does not zoom in.
- A project's versions come before its recent builds, because rolling back is urgent.
  "Change version", beside Deploy, leads to them.
- Every page has its own title, one main heading and a skip link. `PageHeader` makes
  the first two. A link within a page is `rel="external"`, so that the browser moves the
  focus as well.
- What is chosen is coffee, never `cedi`, which means live. Buttons are always `btn`.
- People are round and workspaces are rounded squares, with a picture or a first letter
  (`Avatar`). A photo fills its square, and a logo is kept whole, on white. The browser
  makes each a 256px PNG before it is sent, and the server keeps nothing else.
- Removing something always asks first, in the row it is in.
- A form field never has the name of a function the app calls on its form, such as
  `remove`: it would hide it and stop the app (`tests/form_fields.rs`).
- Getting started counts only what everyone needs, and goes once that is done. Anything
  else in it is marked optional.
- A page that cannot be loaded says so. It never looks empty, or as if all is well.
- Sentence case everywhere. No tracked-out capitals for navigation, buttons or titles.
- JetBrains Mono only for what the machine knows: commits, branches, addresses,
  variable names. Never for labels.
- No invented numbers, no plan limits, no upgrade banners.

## Runtime mapping

`apps/web/src/ui/landing/mod.rs` composes the public surface from Rust Leptos
components. The pre-rasterised land mask and vendored Three.js interop bundle live
under `apps/web/public`. Workspace pages keep the console tokens and control semantics
in `assets/globals.tailwind`.
