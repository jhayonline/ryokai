use leptos::prelude::*;

use super::marks::Arrow;

#[derive(Clone, Copy)]
struct LogLine {
    level: &'static str,
    message: &'static str,
    tone: &'static str,
}

const LOG_LINES: [LogLine; 17] = [
    LogLine {
        level: "info",
        message: "exporting layers 5.9s done",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "exporting manifest sha256:1346f21c704c… done",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "exporting config sha256:99f6baf8f5a6… done",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "debug",
        message: "sending tarball",
        tone: "text-[#d69a45]",
    },
    LogLine {
        level: "info",
        message: "importing to docker",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "loading layer d73a2142c0d8 32.77MB / 63.64MB",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "loading layer a1d7d9c2ace0 20.20MB / 20.20MB done",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "loading layer 93f9d3b80d1c 29MB / 29MB done",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "loading layer 8027035124d1 32.77MB / 32.77MB done",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "loading layer 812d0641843e 122MB / 122MB done",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "DONE 9.0s",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "exporting to docker image format",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "sending tarball 4.8s done",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "info",
        message: "DONE 9.9s",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "success",
        message: "Railpack build complete.",
        tone: "text-[#48c989]",
    },
    LogLine {
        level: "info",
        message: "release ryokai-web-20261118 promoted",
        tone: "text-[#5ba7e8]",
    },
    LogLine {
        level: "ready",
        message: "Deployment complete · listening on :3000",
        tone: "text-[#48c989]",
    },
];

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
                        "Watch the image build, follow every imported layer and know exactly when the release is live in Accra."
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
                            "dashboard.ryokai.gh/deployments/ryokai-web"
                        </span>
                    </div>

                    <div class="relative min-h-[31rem] bg-[#06090d] sm:min-h-[38rem] lg:min-h-[43rem]">
                        <div class="absolute inset-0 overflow-hidden opacity-35 blur-[1.5px]" aria-hidden="true">
                            <aside class="absolute inset-y-0 left-0 hidden w-48 border-r border-white/10 bg-[#0a0e13] p-5 sm:block">
                                <div class="h-4 w-24 rounded bg-white/20"></div>
                                <div class="mt-8 space-y-4">
                                    {(0..7).map(|index| view! {
                                        <div class="flex items-center gap-3">
                                            <span class="size-3 rounded bg-white/15"></span>
                                            <span class=format!("h-3 rounded bg-white/10 {}", if index == 1 { "w-24" } else { "w-20" })></span>
                                        </div>
                                    }).collect_view()}
                                </div>
                            </aside>

                            <div class="p-5 sm:ml-48 sm:p-8">
                                <div class="flex items-center justify-between">
                                    <div>
                                        <div class="h-4 w-32 rounded bg-white/20"></div>
                                        <div class="mt-3 h-3 w-48 rounded bg-white/10"></div>
                                    </div>
                                    <div class="h-9 w-28 rounded bg-white/20"></div>
                                </div>
                                <div class="mt-8 grid grid-cols-2 gap-4 lg:grid-cols-4">
                                    {(0..4).map(|_| view! {
                                        <div class="h-24 rounded-lg border border-white/10 bg-white/5 p-4">
                                            <div class="h-3 w-14 rounded bg-white/15"></div>
                                            <div class="mt-5 h-5 w-20 rounded bg-white/20"></div>
                                        </div>
                                    }).collect_view()}
                                </div>
                                <div class="mt-5 h-72 rounded-lg border border-white/10 bg-white/5"></div>
                            </div>
                        </div>

                        <div class="absolute inset-4 z-10 flex flex-col overflow-hidden rounded-lg border border-white/10 bg-[#18191d] shadow-[0_25px_80px_rgba(0,0,0,0.7)] sm:inset-x-[9%] sm:inset-y-[7%] lg:inset-x-[13%]">
                            <div class="flex items-center justify-between border-b border-white/8 px-4 py-4 sm:px-6">
                                <div>
                                    <div class="flex items-center gap-3">
                                        <h3 class="font-[var(--font-sans)] text-sm font-semibold text-white sm:text-base">"Deployment"</h3>
                                        <span class="rounded border border-white/10 bg-white/5 px-2 py-1 font-[var(--font-mono)] text-[0.6rem] uppercase tracking-[0.1em] text-[#9da3ae]">"258 lines"</span>
                                    </div>
                                    <p class="mt-1 font-[var(--font-sans)] text-[0.7rem] text-[#8c929d] sm:text-xs">"ryokai/web · production · accra-1"</p>
                                </div>
                                <span class="font-[var(--font-mono)] text-sm text-[#8c929d]" aria-hidden="true">"×"</span>
                            </div>

                            <div class="min-h-0 flex-1 overflow-hidden bg-[#090a0c] p-3 sm:p-5">
                                <div class="h-full overflow-hidden rounded border border-white/5 bg-[#050607] p-3 font-[var(--font-mono)] text-[0.58rem] leading-[1.65] sm:p-4 sm:text-[0.68rem] lg:text-xs">
                                    {LOG_LINES.into_iter().enumerate().map(|(index, line)| view! {
                                        <div class=if line.level == "debug" { "-mx-3 flex min-w-max gap-3 bg-[#7a3f13]/45 px-3 sm:-mx-4 sm:px-4" } else { "flex min-w-max gap-3" }>
                                            <span class="w-6 shrink-0 text-right text-white/25">{format!("{:03}", index + 426)}</span>
                                            <span class=format!("w-12 shrink-0 {}", line.tone)>{format!("[{}]", line.level)}</span>
                                            <span class=if line.level == "ready" { "text-[#76dda7]" } else { "text-[#d7d9dd]" }>{line.message}</span>
                                        </div>
                                    }).collect_view()}
                                </div>
                            </div>

                            <div class="flex items-center justify-between border-t border-white/8 px-4 py-3 sm:px-6">
                                <span class="flex items-center gap-2 font-[var(--font-mono)] text-[0.65rem] uppercase tracking-[0.12em] text-[#48c989]">
                                    <span class="size-2 rounded-full bg-[#48c989] shadow-[0_0_14px_rgba(72,201,137,0.7)]"></span>
                                    "Live"
                                </span>
                                <span class="font-[var(--font-mono)] text-[0.65rem] text-[#8c929d]">"1m 08s"</span>
                            </div>
                        </div>
                    </div>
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
