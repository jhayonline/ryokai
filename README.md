# Ryokai

A Ghana-focused, cloud-native application hosting platform. Connect GitHub, pick a repository, deploy.

Usage-based billing in Ghana cedis, paid from a prepaid mobile-money wallet. Eligible applications sleep when idle and incur no compute charge while asleep. Costs are disclosed before deployment and visible live in the dashboard, bounded by a spending limit the customer sets.

Built with Next.js and TypeScript for the frontend and main backend, Rust for the infrastructure workers, and Kubernetes for the runtime — on infrastructure operated locally.

## Status

Design stage. No implementation yet.

- [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) — domain model, service topology, deploy path, isolation, scale-to-zero, billing, where it runs, security, repository layout, risks.
- [docs/ROADMAP.md](./docs/ROADMAP.md) — the phased build order, from decisions through soft launch.

## Reading order

Start with ARCHITECTURE.md §1–3 for the product shape, the domain vocabulary and how the tiers divide. §6 (scale-to-zero) and §7 (billing) are where the product differentiates and where most of the new engineering is. ROADMAP.md phase 0 lists the four decisions that need answers before any code is written.
