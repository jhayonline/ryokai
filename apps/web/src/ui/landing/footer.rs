use leptos::prelude::*;

/// Until there is a policy to link to.
const PRIVACY: &str = "mailto:hello@ryokai.gh?subject=Privacy";

#[derive(Clone, Copy)]
struct FooterLink {
    href: &'static str,
    label: &'static str,
}

#[derive(Clone, Copy)]
struct Column {
    heading: &'static str,
    links: &'static [FooterLink],
}

const PLATFORM_LINKS: [FooterLink; 4] = [
    FooterLink {
        href: "#stacks",
        label: "Frameworks",
    },
    FooterLink {
        href: "#work",
        label: "How a deploy goes",
    },
    FooterLink {
        href: "#rates",
        label: "Rates",
    },
    FooterLink {
        href: "#why",
        label: "Why Ryokai",
    },
];
const ACCOUNT_LINKS: [FooterLink; 4] = [
    FooterLink {
        href: "/sign-up",
        label: "Start deploying",
    },
    FooterLink {
        href: "/sign-in",
        label: "Sign in",
    },
    FooterLink {
        href: "#start",
        label: "Start a deploy",
    },
    FooterLink {
        href: "mailto:hello@ryokai.gh",
        label: "Talk to us",
    },
];
const COMPANY_LINKS: [FooterLink; 3] = [
    FooterLink {
        href: "mailto:hello@ryokai.gh",
        label: "hello@ryokai.gh",
    },
    FooterLink {
        href: PRIVACY,
        label: "Privacy",
    },
    FooterLink {
        href: "#rates",
        label: "What it costs",
    },
];
const COLUMNS: [Column; 3] = [
    Column {
        heading: "Platform",
        links: &PLATFORM_LINKS,
    },
    Column {
        heading: "Account",
        links: &ACCOUNT_LINKS,
    },
    Column {
        heading: "Company",
        links: &COMPANY_LINKS,
    },
];

#[component]
pub(super) fn Footer() -> impl IntoView {
    view! {
        <footer class="rx-footer rx-light">
            <div class="rx-shell">
                <div class="rx-footer__top">
                    <div class="rx-footer__brand">
                        <span class="rx-footer__mark" aria-hidden="true">
                            "Ryo"<b>"kai"</b>
                        </span>

                        <p class="rx-footer__pitch">
                            "Ryokai is the shortest way from a repository to an application running in Accra, billed in cedis."
                        </p>

                        <form
                            class="rx-footer__signup"
                            action="/api/price-alerts"
                            method="post"
                            aria-label="Price changes"
                        >
                            <input name="name" placeholder="Your name" autocomplete="name"/>
                            <input
                                name="email"
                                type="email"
                                placeholder="Email address"
                                autocomplete="email"
                                required=true
                            />
                            <button type="submit">"Tell me when prices change"</button>
                        </form>

                        // The form comes back to one of these, which is then shown.
                        <p id="price-alerts-saved" class="rx-footer__legal rx-footer__said" role="status">
                            "Thank you. We'll email you when a price changes."
                        </p>
                        <p id="price-alerts-invalid" class="rx-footer__legal rx-footer__said" role="status">
                            "That does not look like an email address. Please check it and try again."
                        </p>
                        <p id="price-alerts-failed" class="rx-footer__legal rx-footer__said" role="status">
                            "We could not save that. Please try again later, or email hello@ryokai.gh."
                        </p>

                        <p class="rx-footer__legal">
                            "We keep your name and email only to tell you when a price changes. To be removed, email hello@ryokai.gh."
                        </p>

                        <p class="rx-footer__meta">
                            <span>"© 2026 Ryokai"</span>
                            <a href=PRIVACY>"Privacy"</a>
                            <span>"Made in Accra"</span>
                        </p>
                    </div>

                    <div class="rx-footer__cols">
                        {COLUMNS.into_iter().map(|column| view! {
                            <nav aria-label=column.heading>
                                <p>{column.heading}</p>
                                <ul>
                                    {column.links.iter().copied().map(|link| view! {
                                        <li><a href=link.href>{link.label}</a></li>
                                    }).collect_view()}
                                </ul>
                            </nav>
                        }).collect_view()}
                    </div>
                </div>
            </div>

            <div class="rx-shell">
                <div class="rx-footer__sign" aria-hidden="true">
                    <svg viewBox="0 0 1000 188" preserveAspectRatio="xMidYMin meet">
                        <text
                            x="0"
                            y="188"
                            textLength="1000"
                            lengthAdjust="spacingAndGlyphs"
                            font-size="256"
                            font-weight="800"
                            fill="currentColor"
                            style="font-family:var(--font-display)"
                        >
                            "RYOKAI"
                        </text>
                    </svg>
                </div>
            </div>
        </footer>
    }
}
