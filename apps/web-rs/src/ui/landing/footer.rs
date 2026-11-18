use leptos::prelude::*;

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
        href: "/privacy",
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

#[derive(Clone, Copy)]
struct Social {
    label: &'static str,
    href: &'static str,
    path: &'static str,
}

const SOCIAL: [Social; 4] = [
    Social {
        label: "GitHub",
        href: "https://github.com",
        path: "M12 2a10 10 0 0 0-3.16 19.49c.5.09.68-.22.68-.48v-1.7c-2.78.6-3.37-1.34-3.37-1.34-.45-1.16-1.11-1.47-1.11-1.47-.91-.62.07-.6.07-.6 1 .07 1.53 1.03 1.53 1.03.9 1.52 2.34 1.08 2.91.83.09-.65.35-1.09.63-1.34-2.22-.25-4.56-1.11-4.56-4.94 0-1.09.39-1.98 1.03-2.68-.1-.25-.45-1.27.1-2.64 0 0 .84-.27 2.75 1.02a9.5 9.5 0 0 1 5 0c1.91-1.29 2.75-1.02 2.75-1.02.55 1.37.2 2.39.1 2.64.64.7 1.03 1.59 1.03 2.68 0 3.84-2.34 4.68-4.57 4.93.36.31.68.92.68 1.85v2.74c0 .27.18.58.69.48A10 10 0 0 0 12 2Z",
    },
    Social {
        label: "X",
        href: "https://x.com",
        path: "M17.53 3h3.04l-6.64 7.59L21.75 21h-5.9l-4.62-6.04L5.94 21H2.9l7.1-8.12L2.5 3h6.05l4.18 5.52L17.53 3Zm-1.07 16.17h1.68L7.6 4.74H5.8l10.66 14.43Z",
    },
    Social {
        label: "LinkedIn",
        href: "https://linkedin.com",
        path: "M4.98 3.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5ZM3 9h4v12H3V9Zm7 0h3.8v1.71h.05c.53-.95 1.83-1.95 3.76-1.95C21.6 8.76 22 11 22 14v7h-4v-6.3c0-1.5-.03-3.44-2.1-3.44-2.1 0-2.42 1.64-2.42 3.33V21h-4V9Z",
    },
    Social {
        label: "Discord",
        href: "https://discord.com",
        path: "M19.3 5.34A16.2 16.2 0 0 0 15.3 4.1l-.2.4a15 15 0 0 1 3.5 1.1 12.9 12.9 0 0 0-10.5-.4c-.4.2-.8.3-1.1.5A15 15 0 0 1 8.9 4.5L8.7 4.1A16.2 16.2 0 0 0 4.7 5.34C2.2 9.06 1.5 12.7 1.85 16.27a16.3 16.3 0 0 0 5 2.53l.6-.9a1.5 1.5 0 0 1-.9-.7l.5.2c3.2 1.5 6.7 1.5 9.9 0l.5-.2c-.2.3-.5.5-.9.7l.6.9a16.3 16.3 0 0 0 5-2.53c.4-4.14-.7-7.75-2.85-10.93ZM8.9 14.4c-1 0-1.8-.9-1.8-2s.8-2 1.8-2 1.8.9 1.8 2-.8 2-1.8 2Zm6.2 0c-1 0-1.8-.9-1.8-2s.8-2 1.8-2 1.8.9 1.8 2-.8 2-1.8 2Z",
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
                            action="/api/notify"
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

                        <p class="rx-footer__legal">
                            "We write when a rate changes and at no other time. One click to stop."
                        </p>

                        <ul class="rx-footer__social">
                            {SOCIAL.into_iter().map(|item| view! {
                                <li>
                                    <a href=item.href aria-label=item.label>
                                        <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
                                            <path d=item.path fill="currentColor"/>
                                        </svg>
                                    </a>
                                </li>
                            }).collect_view()}
                        </ul>

                        <p class="rx-footer__meta">
                            <span>"© 2026 Ryokai"</span>
                            <a href="/privacy">"Privacy"</a>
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
