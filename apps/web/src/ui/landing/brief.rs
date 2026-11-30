use leptos::prelude::*;

use super::marks::Arrow;

/// The end of the build log of a real deployment, as the console shows it: the
/// production release of `ryokai-static-site-test` on 24 November 2026.
const BUILD_LOG: &str = "/assets/landing/build-log.webp";
const BUILD_LOG_PHONE: &str = "/assets/landing/build-log-phone.webp";

#[component]
pub(super) fn Brief() -> impl IntoView {
    view! {
        <section
            id="start"
            class="rx-dark rx-screen relative overflow-hidden py-24 sm:py-32"
            style="scroll-margin-top:5rem"
            aria-labelledby="deploy-showcase-title"
        >
            <div class="rx-shell">
                <div class="mx-auto max-w-4xl text-center">
                    <p class="font-[var(--font-mono)] text-xs uppercase tracking-[0.18em] text-[var(--rx-coffee-lift)]">
                        "A deploy you can actually inspect"
                    </p>
                    <h2
                        id="deploy-showcase-title"
                        class="mt-5 font-[var(--font-display)] text-[clamp(2.7rem,6vw,5.7rem)] font-black uppercase leading-[0.92] tracking-[-0.055em] text-white"
                    >
                        "Every layer. Every line."
                    </h2>
                    <p class="mx-auto mt-6 max-w-2xl font-[var(--font-sans)] text-base leading-7 text-[var(--rx-on-dark-dim)] sm:text-lg">
                        "Watch your image build, follow every layer and see when the release goes live. This is a real build log from Ryokai."
                    </p>
                </div>

                <div
                    class="relative mx-auto mt-14 max-w-6xl overflow-hidden rounded-xl border border-[#26354a] bg-[#03070c] shadow-[0_30px_110px_rgba(0,0,0,0.62)] sm:mt-18"
                    data-deployment-showcase
                >
                    <div class="flex h-14 items-center gap-4 border-b border-[#26354a] bg-[#07101c] px-5 sm:h-16 sm:px-7">
                        <div class="flex gap-2" aria-hidden="true">
                            <span class="size-3 rounded-full bg-[#526174]"></span>
                            <span class="size-3 rounded-full bg-[#526174]"></span>
                            <span class="size-3 rounded-full bg-[#526174]"></span>
                        </div>
                        <span class="ml-2 truncate font-[var(--font-mono)] text-xs tracking-[0.06em] text-[#7d899a] sm:text-sm">
                            "ryokai-static-site-test / production"
                        </span>
                    </div>

                    <picture>
                        <source media="(max-width: 639px)" srcset=BUILD_LOG_PHONE width="764" height="1293"/>
                        <img
                            src=BUILD_LOG
                            width="2300"
                            height="1341"
                            loading="lazy"
                            decoding="async"
                            class="block h-auto w-full"
                            alt="The end of a real build log in Ryokai. It adds the image's layers and labels, saves and publishes the image, releases it as revision 3, then says: Revision 3 is serving. The whole log has 69 lines."
                        />
                    </picture>
                </div>

                <div class="mt-10 flex flex-wrap justify-center gap-3">
                    <a class="rx-btn" href="/sign-up">
                        "Start deploying"
                        <Arrow/>
                    </a>
                    <a class="rx-btn rx-btn--ghost" href="#rates">
                        "See the rates"
                        <Arrow/>
                    </a>
                </div>
            </div>
        </section>
    }
}
