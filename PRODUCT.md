# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

**First: solo developers.** One person builds, deploys and pays for their own projects or freelance client work, usually with no server experience. When needs conflict, theirs come first.

**Also: small product teams.** Workspaces, roles and the audit log serve them, and stay out of the way of someone working alone. The roles are `owner`, `maintainer`, `engineer` and `observer`.

## Product Purpose

Ryokai hosts applications for developers in Ghana. They connect a GitHub repository, and Ryokai builds it, runs it and gives it an address. They pay in cedis for what they use.

The signed-in app's most important job is to let someone **see what is live and fix it**: tell at a glance whether each app is working, find out why a deploy failed, and fix it or roll back. Getting a new app online and keeping track of costs also matter, but come after that.

It succeeds when a solo developer can do that quickly without knowing how servers work.

## Positioning

**Costs you can predict** is the main promise:

- Prices and bills are in Ghana cedis.
- The wallet is paid in advance, so the balance limits what can be spent. Top-ups offer MTN Mobile Money, Telecel Cash and AT Money.
- Web apps that are set up to sleep use no compute while idle. Their databases still cost money. Always say both together.
- **No app can sleep yet.** It is built, but `forge` always keeps one copy running and sleep is off by default, with no setting to change either. Say that a running app is charged even when nobody is using it, until this changes.
- Storage and bandwidth have prices but are not charged yet. Neither are the copies that check a release; what is live is charged as usual.

Two other commitments support it: apps hosted in Accra with support in Ghana's timezone, and deploying without having to configure servers.

## Operating Context

- **Laptop:** most building, deploying and settings changes, beside a code editor.
- **Phone:** urgent checks and fixes. Someone away from their laptop must be able to see whether an app is down, read why, roll back and top up.
- **Slow or costly data:** pages must load quickly and use little data, including on mobile data or a hotspot.
- Code comes from GitHub through a GitHub App. A push to an environment's branch starts a deploy.

## Capabilities and Constraints

### What the signed-in app covers

Overview, projects, deployments, domains, databases, usage, billing, team, audit log and settings.

- Build and deploy settings, including a release check page; encrypted environment variables; and values used only in release checks.
- Build logs, live app logs, a picture of the live site, rollbacks without a rebuild, and pull request previews.
- Managed PostgreSQL and Valkey. The restore screens exist, but as of 2026-11-29 restores have not been tested from start to finish on a cluster, and must not be presented as proven.

### What interface copy must get right

- **A rollback brings back code, not data.** It uses the current variables unless the customer chooses the old ones. It does not undo database changes.
- **A release is checked before the site switches to it,** except the first one and a retry of the revision the environment is already set to. If the check fails, the site is not switched.
- **A check protects only data Ryokai hosts.** PostgreSQL databases are copied, and caches start empty. Databases and services hosted elsewhere are real unless the customer sets values for checks.
- **A release can be stopped for breaking the live version.** "Release anyway" changes the real data once it goes live, and a rollback may not fix the site.
- **A check's copy has a size limit** (512 MB by default). Over it, new releases and rollbacks to another revision cannot go live.
- **A suspended environment keeps its data,** but its apps stop until the wallet is topped up.
- **Reveal one secret at a time.** Check values can never be shown again after they are saved.

### Terms

Workspace, project, environment, deployment, revision, wallet. A deployment is one attempt to release. A revision is a version that can be rolled back to. `docs/ARCHITECTURE.md` section 2 defines them.

### Gaps and undecided

As of 2026-11-29:

- **Customers cannot set a spending limit.** The treasury can enforce one (`budget_rules`), but nothing in the web app sets it. `docs/ARCHITECTURE.md` calls it a core promise. Do not say or imply that customers can set one until they can.
- **Nothing asks a customer to approve a build plan.** Connecting a repository queues its first deploy. The landing page says otherwise ("You approve the plan before anything runs."). Which one should change is undecided. Do not repeat the claim.
- **Payments:** Paystack is used when its key is set, and a sandbox that moves no money otherwise. Before real money is taken, `docs/PAYMENTS.md` says to confirm the current fees and levies and state them exactly.

### Technical

- Rust, Leptos and Tailwind. Pages are rendered on the server, then made interactive in the browser with WebAssembly.
- The landing page and the app share one stylesheet, `apps/web/assets/globals.tailwind`.

## Brand Commitments

- The name is **Ryokai**.
- **The landing page must not change.** The owner likes it as it is (2026-11-29). This includes changes through shared styles, fonts, tokens or the page template: compare it before and after any shared change. Wrong claims on it are raised with the owner, not edited.
- Plain words and sentence case in the app, following `DESIGN.md`.

## Evidence on Hand

**Ryokai has not launched. No one outside the team uses it.** There are no customers, testimonials, case studies, press, uptime figures or customer results. Do not invent any.

- `DESIGN.md` says landing page prices and wake times must come from the product's own data. Do not write in figures of your own.
- The portraits and companies on the landing page are invented, and labelled "Illustrative profiles · generated portraits and fictional companies". They are not evidence, and must not be reused as customers.
- Hosting in Accra and local support are commitments, not measured results. Do not add speed, uptime or response time figures without evidence.

## Product Principles

1. **Show what is live first.** Whether each app is working comes before everything else.
2. **Every failure says what happened, whether the site is still up, and what to do next,** in words that need no server knowledge.
3. **Never let a cost be a surprise.** Say what something costs before the customer commits, and what keeps costing money while an app sleeps.
4. **Say what an action cannot undo before it is taken,** above all when it changes data.
5. **An urgent fix has to work on a phone, on slow data.** A laptop can offer more, but must not be needed to see that an app is down, find out why, roll back or top up.

## Accessibility & Inclusion

The goal is **WCAG 2.2 AA** across Ryokai's interface. This is a goal, not a claim that it is met: it has not been audited. Where the landing page falls short, raise it with the owner, because that page must not change. Reduced motion is respected.
