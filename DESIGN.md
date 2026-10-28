# Ryokai design context

## Intent

Ryokai is a Ghanaian application-hosting platform for independent developers and
small product teams. Its public landing page has one job: make deployment feel
immediate, local, and financially legible before a visitor creates an account.

## Visual direction

**Name:** Precision infrastructure.

The UI combines the credibility of a financial instrument with the spatial
confidence of a deployment network. It avoids generic SaaS gradients and
dashboard-card clutter. The memorable element is a dark **Accra deployment
field**: an abstract coordinate grid with live-looking regional nodes that makes
the local infrastructure promise visible without pretending to be a literal map.

## Tokens

| Token | Value | Role |
| --- | --- | --- |
| Paper | `#dfe4e0` | Main application surface |
| Paper bright | `#eef1ec` | Raised editorial surface |
| Ink | `#16231c` | Primary text and dark hero |
| Cedi | `#2f6b4f` | Available/running state and primary brand action |
| Charge | `#8c2b2b` | Metered cost state |
| Gold | `#b9872b` | Focus and rare emphasis |
| Plate | `#3a4a6b` | Secondary system data |

Use Bodoni Moda only for editorial/display moments and Archivo for operational
copy, labels, figures, and controls. Controls are compact, squared, and
deliberate; no decorative gradients or soft floating shadows.

## Layout contracts

- Public pages use a 5xl frame with a compact masthead and an expansive hero.
- Hero content is a split editorial/data composition at desktop and becomes a
  single readable stack below `lg`.
- Tiny uppercase tracking labels identify real information groups; never use
  arbitrary step numbers.
- Every primary action has a direct label and visible focus state.
- Reduced motion removes ambient node pulses and transition flourishes.

## Runtime mapping

The canonical tokens live in `apps/web/src/app/globals.css` under `@theme`.
Public-page composition classes also live there so the visual system does not
drift into inline one-off styles. `apps/web/src/app/page.tsx` composes the
marketing surface; existing workspace pages retain the same tokens and control
semantics.
