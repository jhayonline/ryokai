# Landing Page Visual Refresh Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give Ryokai's public landing page a memorable, confident hosting-platform interface while preserving its established brand tokens and claims.

**Architecture:** Keep the page server-rendered and dependency-free. A small, presentational deployment-field component will make the local-region promise visual; global CSS will hold the shared marketing surface tokens and responsive/reduced-motion behavior.

**Tech Stack:** Next.js App Router, React 19, Tailwind CSS v4, Bun test.

**Spec:** `docs/superpowers/specs/2026-10-28-landing-page-visual-refresh-design.md`

## Global Constraints

- Reuse the exact existing Ryokai colors and current Google font families.
- Do not alter authenticated workflows, pricing, or deployment behavior.
- Keep the dark hero illustration additive and non-essential to content comprehension.
- Commit each independently testable task directly to `main`; do not create a branch.

## Review Focus

- Narrow viewports must retain a single-column readable hero with untangled CTAs.
- The public promise and the local Accra detail must remain visible in server-rendered markup.
- Decorative network elements must not create noisy motion under reduced-motion preferences.
- Existing `/sign-up`, `/sign-in`, and `#cost` routes must remain usable.
- The application must build without new package dependencies.

### Task 1: Establish the public visual contract

**Files:**
- Create: `DESIGN.md`
- Create: `docs/superpowers/specs/2026-10-28-landing-page-visual-refresh-design.md`
- Create: `docs/superpowers/plans/2026-10-28-landing-page-visual-refresh.md`

- [ ] Document the approved visual direction, palette mapping, responsive constraints, and design alternatives.
- [ ] Commit the documentation.

### Task 2: Build the hero and deployment field

**Files:**
- Create: `apps/web/src/app/page.test.tsx`
- Modify: `apps/web/src/app/page.tsx`
- Modify: `apps/web/src/app/globals.css`

**Produces:** A server-rendered hero exposing the deployment promise, source-to-region proof rail, and an accessible decorative Accra deployment field.

- [ ] Write a failing test that expects the hero's new product proof and Accra deployment label.
- [ ] Run that test and verify it fails before implementation.
- [ ] Implement the semantic hero markup and CSS surface, preserving existing routes.
- [ ] Run the focused test and typecheck/build.
- [ ] Commit the public-page redesign.

### Task 3: Visual verification and polish

**Files:**
- Modify: `apps/web/src/app/page.tsx` and/or `apps/web/src/app/globals.css` only if verification identifies a defect.

- [ ] Render the landing page in a real browser at desktop and narrow widths.
- [ ] Check visual hierarchy, keyboard focus, and reduced-motion behavior.
- [ ] Run the strict UI audit, typecheck, build, and project tests; record environment-blocked database tests.
- [ ] Commit any verification-driven polish separately.

### Task 4: Extend the page into a full platform narrative

**Files:**
- Modify: `apps/web/src/app/page.test.tsx`
- Modify: `apps/web/src/app/page.tsx`
- Modify: `apps/web/src/app/globals.css`

**Produces:** A complete, evidence-led marketing sequence: deployment journal,
local-region explanation, wallet-control panel, closing CTA, and dark footer.

- [ ] Write a failing rendering test for the three proof modules and closing CTA.
- [ ] Run it to confirm the modules do not yet exist.
- [ ] Build the composed sections from semantic HTML and decorative inline SVG/CSS,
      without new packages or fabricated product claims.
- [ ] Run focused tests, typecheck, static audit, and visual inspection.
- [ ] Commit the narrative extension directly to `main`.
