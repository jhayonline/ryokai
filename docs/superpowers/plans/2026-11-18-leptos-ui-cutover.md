# Leptos UI Cutover Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the completed Leptos application the canonical `apps/web` UI, retain only the temporary Next.js backend in `apps/next-server`, merge the result into `main`, and retire the linked migration worktree.

**Architecture:** The Rust/Leptos package moves from `apps/web-rs` to `apps/web` and owns the web entry point. Next route handlers and server modules move to `apps/next-server`; Next pages, components, and UI assets are removed. Repository scripts, Cargo metadata, deployment paths, and server-side imports follow the new ownership.

**Tech Stack:** Rust 2024, Leptos 0.8, Cargo Leptos, Tailwind CSS, Next.js 16 API route handlers, Bun.

**Spec:** `docs/superpowers/specs/2026-11-18-rust-full-stack-migration-design.md`

## Global Constraints

- Preserve the completed Leptos UI and its browser behavior exactly.
- Preserve all 38 Next API route handlers and `src/server` backend modules.
- Do not carry Next page/component UI code into `apps/next-server`.
- Preserve unrelated main-tree files, including the untracked root `ryokai-logo.svg`.
- Remove `.worktrees/leptos-ui` only after the merged main checkout passes verification.

## Review Focus

- Cargo Leptos must resolve its manifest, assets, styles, and public paths after the rename.
- The Next backend package must typecheck without UI files.
- Root development commands must start Leptos, not Next.
- Server-side scripts and deployment manifests must reference `apps/next-server` where appropriate.
- Git worktree removal must not discard unmerged or untracked source changes.

---

### Task 1: Checkpoint the completed Leptos UI

**Files:**
- Modify: current `feat/leptos-ui` working tree

**Interfaces:**
- Produces: a committed, recoverable Leptos UI checkpoint before structural moves.

- [ ] Run `cargo leptos build -p ryokai-web-ui` and `cargo test -p ryokai-web-ui`.
- [ ] Commit all source/assets required by the completed UI, excluding generated audit output.

### Task 2: Replace the active web app and isolate the Next backend

**Files:**
- Move: `apps/web-rs` to `apps/web`
- Create: `apps/next-server` from the backend subset of the former `apps/web`
- Modify: `Cargo.toml`, `package.json`, `bun.lock`, deployment files, scripts, docs, and Rust path references
- Test: `tools/ui-xtask/tests/repository_layout.rs`

**Interfaces:**
- Consumes: the Task 1 UI checkpoint.
- Produces: canonical Leptos `apps/web` and backend-only `apps/next-server` packages.

- [ ] Add a repository-layout test asserting the new ownership and run it to observe failure.
- [ ] Move the apps, retain backend-only Next files, and update every live path reference.
- [ ] Run the layout test, Leptos build/tests, Next typecheck/tests, and repository searches.
- [ ] Commit the cutover.

### Task 3: Integrate and retire the linked worktree

**Files:**
- Modify: `main` through a non-conflicting merge
- Remove: `.worktrees/leptos-ui` after successful integration

**Interfaces:**
- Consumes: verified `feat/leptos-ui` commits.
- Produces: the final layout in `/home/jhayonline/software/personal/ryokai`.

- [ ] Merge `feat/leptos-ui` into `main` while preserving `ryokai-logo.svg`.
- [ ] Re-run the layout test and core Leptos/Next checks from the main checkout.
- [ ] Confirm the linked worktree is clean, remove it with `git worktree remove`, and prune metadata.
