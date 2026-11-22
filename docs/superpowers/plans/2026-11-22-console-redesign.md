# Console Redesign Implementation Plan

> **For agentic workers:** Execute task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Commit at the end of each task on `main`.

**Goal:** The console (everything after sign-in) feels like a product, not a set of forms.
- It moves into Ryokai's **dark room**: `#121214`, cards on `#1b1b20` and `#0a0a0c`, the newsprint halftone, and **roasted coffee** as the one accent.
- The layout learns from dashboards people already know (a sidebar with icons, a top bar with the workspace and a Create button, content on an inset panel, stat tiles, illustrated empty states, a stepped deploy flow), without borrowing any of their marks, words or artwork.
- It goes further than they do in three ways:
  - every number on screen is real;
  - every empty state teaches the next step;
  - deploying is one continuous flow that ends watching the build live.

**Architecture:**
- **Tokens:** the console reads its colours from named tokens in `assets/globals.tailwind` (`paper`, `ink`, `rule`, `cedi`, `fail`, `work`, …). Task 1 redefines them for a dark console inside `.console`, so every existing page changes in one step. Later tasks change layouts, not colours.
- **Components:** new shared pieces live in `ui/console/kit.rs`.
- **Data:** pages keep their server functions; new numbers come from existing services, plus one small read (counts for the overview).

**Tech Stack:** as before. Illustrations are hand-written inline SVG in Ryokai's coffee line work: no image files, no icon font, no new dependency.

## Global Constraints

- **The palette:**
  - **Coffee** (`--rx-coffee`, `--rx-coffee-lift`, `--rx-coffee-bright`) still means *primary, selected, live-in-this-place*.
  - **Status keeps its own inks,** retuned for dark: cedi green means running, red means failed, blue-grey means in progress, and amber means charged while asleep.
  - No purple, no gradients between rooms, no mascot.
- **No invented numbers.** A tile shows a real count or doesn't exist. Plan limits, prices and upgrade banners wait for billing.
- **No dead ends.** Sidebar items for things that don't exist yet (Domains, Databases) show a quiet **Soon** tag and aren't links. Source options that aren't built (GitLab, upload, Docker image, Dockerfile) appear in the deploy flow as **Soon**, so the shape of the product is visible without anything pretending to work.
- **Accessibility:**
  - contrast at least 4.5:1 for text on the dark surfaces, checked per token;
  - visible focus rings in coffee;
  - every icon-only control has a label;
  - reduced motion is respected.
- **Mobile layout is out of scope for now,** as asked. Nothing is done that would prevent it later.
- **Every existing test keeps passing.** Tests that read page text are updated only where the wording deliberately changes.

## Decisions taken (flag in review if you disagree)

1. **The console is dark, and the public site keeps its two rooms.** The landing page's dark room already *is* "where the machine talks"; the console is where the machine talks to you. Sign-in and sign-up pages move to dark too, so there's no flash of white between them.
2. **The shell:**
   - **Sidebar:**
     - the wordmark at the top;
     - grouped items with line icons: *Overview, Deploy, Projects, Deployments*, then *Domains (soon), Databases (soon)*, then *Usage, Billing, Team, Audit log*;
     - at the bottom, *Settings* and the person's account.
   - **Top bar:** the workspace switcher (initial, name and role, with a menu of the person's workspaces and *New workspace*), then a breadcrumb (`luxid / Projects / latest-react-portfolio`), then a coffee **New project** button on the right.
   - **Content** sits on a rounded inset panel one shade lighter than the frame.
3. **Overview** is a new page and the workspace's home:
   - **Greeting:** "Good morning, Jhay", from the time of day in the browser.
   - **Four stat tiles:** projects, live sites, deploys in the last 7 days, and failed in the last 7 days. Each is a link to the filtered list.
   - **Recent deployments:** the latest five, with status, commit and time.
   - **Projects:** the first six as cards.
   - **Getting started:** in place of an upgrade banner, a checklist that ticks itself from real state: *Connect GitHub · Deploy a project · Add an environment variable · Invite a teammate*. It disappears once everything is done.
4. **Projects** gets a page header with its own illustration, then a search box (the `/` key focuses it, and it filters as you type in the browser), then a **card grid**:
   - the site picture at 16:10;
   - the name and a status badge;
   - the address;
   - the last deploy's commit and message, and when.

   With no projects, an illustrated empty state over the halftone, with one action.
5. **New project** opens on a start page shaped like Netlify's (asked for in review, in place of a vertical stepper):
   - **The opening line,** large: "Let's put your project online".
   - **Import a Git repository:** a row of rounded provider buttons. GitHub is live; GitLab and Bitbucket are present, marked *Soon*, and aren't buttons.
   - **Upload your project files:** a dashed drop area, marked *Soon* until upload exists.
   - **No AI-agent box,** because there's no such product.

   Choosing GitHub leads to three focused screens, each with a small "step 2 of 4" line, since they're a real sequence:
   - **Repository:** the installations and search, from today's page.
   - **Configure:** project name, branch, folder and environment variables, all set before the first build.
   - **Deploy:** the live build log in place, ending with a link to the project.

   The service behind it gains branch, folder and variables at creation. Variables go through `secrets::set` in the same transaction as the project, so a first deploy that needs `API_URL` doesn't fail and have to be redone.
6. **Project page** gets tabs under the header (**Overview · Deployments · Logs · Settings**), each its own URL, so a link to a tab works. Settings moves under the tab; the old address redirects.
7. **One visual kit**, used by every page:
   - `PageHeader` (title, description, optional illustration, actions);
   - `StatTile`;
   - `StatusBadge` (a dot and a label, pulsing while in progress);
   - `EmptyState` (an icon tile, a title, a sentence and an action, over the halftone);
   - `Card`, `SearchField`, `Skeleton` and `Kbd`.
8. **Not taken from the reference, on purpose:**
   - a marketing banner on the home page, since there's nothing to sell yet;
   - an AI assistant or mascot;
   - a personal-questions onboarding survey. The checklist in decision 3 gets people further for less friction, and asks nothing we'd have to store.

---

### Task 1: The dark console

**Files:** `apps/web/assets/globals.tailwind`, `apps/web/src/ui/console/shell.rs`, `apps/web/src/ui/auth/pages.rs`, `DESIGN.md`

- [x] **Step 1:** Dark values for every console token inside `.console` (and the auth pages), checked for 4.5:1 contrast. Coffee focus rings. The halftone as a utility.
- [x] **Step 2:** The new shell: sidebar groups and icons, *Soon* items, the top bar with the workspace switcher, breadcrumb and New project, and the inset content panel.
- [x] **Step 3:** Walk every console page by eye for anything that hard-codes a light colour; fix them in place.
- [x] **Step 4:** `DESIGN.md` gains a "Console" section: the room, the tokens and the kit.
  - Outcome: the account pages keep their two panes (a dark brand pane beside the form), which already avoids a white flash, so they were left as they are. The breadcrumb shows the workspace and the section; deeper levels stay in each page's own back link.
- [x] **Step 5: Commit** `feat(web): move the console into the dark room`.

### Task 2: The kit

**Files:** create `apps/web/src/ui/console/kit.rs` and `apps/web/src/ui/console/art.rs` (the illustrations).

- [x] **Step 1:** `PageHeader`, `StatTile`, `StatusBadge`, `EmptyState`, `Card`, `SearchField` (with the `/` shortcut), `Skeleton` and `Kbd`.
- [x] **Step 2:** Four illustrations, as inline SVG coffee line work: *projects* (an isometric stack of sites), *deploy* (a commit becoming a running box), *overview* (a dotted globe with Accra lit, echoing the landing page) and *empty* (an open crate).
- [x] **Step 3:** Replace the ad-hoc status dots and empty paragraphs across existing pages with the kit.
  - Outcome: status is one component (`Status`), so it became a badge (a dot and the word on a wash of its own ink, pulsing while in progress) everywhere at once. Empty states replaced the plain lines on deployments, revisions, recent builds, variables, the audit log and projects. The page header, stat tile, search and skeleton land with the overview and projects pages.
- [x] **Step 4: Commit** `feat(web): add the console kit and illustrations`.

### Task 3: Overview

**Files:** a new `overview.rs` page, an `overview` read in `services/projects.rs` (counts in one query), routes (`/{workspace}` becomes Overview; Projects moves to `/{workspace}/projects`), and tests.

- [x] **Step 1: Tests:**
  - the counts match seeded data;
  - the checklist ticks from real state;
  - another workspace's numbers never appear;
  - every tile links to its filtered list.
- [x] **Step 2: Implement.**
  - Outcome: the greeting uses the server's clock, since Ghana keeps UTC all year. The counts come from one statement in the workspace's scope, and the recent deployments and cards reuse the list and card code. The checklist disappears once all four steps are done.
- [x] **Step 3: Commit** `feat(web): add the workspace overview`.

### Task 4: Projects as cards

- [x] **Step 1: Tests:** the cards show the picture or its fallback, the status, the address and the last deploy; the empty state renders; search filters by name.
- [x] **Step 2: Implement.** The list's server function also returns each project's last deployment and status, still in one query.
  - Outcome: done before Task 3, since the overview reuses the cards. A card's badge shows a build in flight over the environment's own state, so a site that's live but rebuilding says building. With no picture yet, the fallback is muted to sit in the dark room. Cards don't lift on hover; their edge brightens and the picture comes up a little.
- [x] **Step 3: Commit** `feat(web): show projects as cards`.

### Task 5: Deploy as one flow

**Files:**
- `services/projects.rs` (`connect` takes branch, folder and variables);
- the controller and `ConnectInput`;
- a new `new_project.rs` page (the start page and its three screens) replacing `NewProjectPage`;
- tests.

- [x] **Step 1: Tests:**
  - a project created with variables queues its first deployment with a variable set already in place;
  - a bad variable name or folder refuses the whole creation, and nothing is half-made;
  - the *Soon* sources aren't links.
- [x] **Step 2: Implement.**
  - Outcome: there are three steps, not four. *Deploy* lands on the new deployment's own page, which already shows the stages and the live build log. Variables are pasted as a `.env` file (comments, `export` and quotes allowed) and checked line by line before anything is created. They're written as one version just after the build is queued; the releaser attaches the newest variables at release, so the first deploy gets them. The made-up cost box is gone until billing is real. GitHub's return now lands on the repository step.
- [x] **Step 3: Commit** `feat(web): deploy a repository in one flow`.

### Task 6: Project tabs

- [x] **Step 1: Tests:** each tab has its own URL and renders its content; the old settings address redirects; the deployments tab filters to this project.
- [x] **Step 2: Implement**, restyling the project header, revisions, builds and logs with the kit.
  - Outcome: one page component takes the tab, and the router gives each tab its own address, so the settings address needed no redirect. Overview shows recent builds next to revisions, Deployments reuses the day-grouped list filtered to the project, and Logs holds the live runtime tail. Settings renders below the header in its own transition, so its forms keep their state while the header refreshes.
- [x] **Step 3: Commit** `feat(web): split the project page into tabs`.

### Task 7: Acceptance gate

- [ ] **Step 1:** Full suite, clippy, browser build and release build.
- [ ] **Step 2:** In the browser, by eye: every console page in the dark room, no light leftovers, focus visible, and contrast spot-checked.
- [ ] **Step 3:** README status; tick this plan.
- [ ] **Step 4: Commit** `docs: record the console redesign`.

## Done when

Someone signing in lands on an overview that tells them, in real numbers, what's live, what broke and what to do next. Their projects read at a glance by picture, and deploying a repository is one page that ends with the build running in front of them, all in Ryokai's own dark room and coffee.
