use leptos::prelude::*;

use super::shell::{ConsolePage, ConsoleSection, ConsoleShell, Status};

#[component]
pub fn DeploymentsPage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Deployments>
            <ConsolePage title="Deployments" meta="4 recent">
                <ul class="row-list">
                    <DeploymentRow
                        id="dep_01JQ8DY4F98NR"
                        project="storefront"
                        environment="production"
                        branch="main"
                        commit="4b1df28"
                        message="Polish checkout summary"
                        status="live"
                        framework="nextjs"
                        trigger="push"
                    />
                    <DeploymentRow
                        id="dep_01JQ8DQ9VP2EZ"
                        project="payments-api"
                        environment="production"
                        branch="main"
                        commit="816bd30"
                        message="Add settlement reconciliation"
                        status="building"
                        framework="node"
                        trigger="push"
                    />
                    <DeploymentRow
                        id="dep_01JQ7Y6Q1KX5T"
                        project="docs"
                        environment="production"
                        branch="main"
                        commit="bc17e05"
                        message="Refresh quickstart"
                        status="live"
                        framework="astro"
                        trigger="manual"
                    />
                    <DeploymentRow
                        id="dep_01JQ73JXM6V4A"
                        project="payments-api"
                        environment="production"
                        branch="main"
                        commit="054c9fa"
                        message="Tighten webhook validation"
                        status="failed"
                        framework="node"
                        trigger="push"
                        failure="The build command exited with status 1."
                    />
                </ul>
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn DeploymentRow(
    id: &'static str,
    project: &'static str,
    environment: &'static str,
    branch: &'static str,
    commit: &'static str,
    message: &'static str,
    status: &'static str,
    framework: &'static str,
    trigger: &'static str,
    #[prop(optional)] failure: Option<&'static str>,
) -> impl IntoView {
    let href = format!("/northstar/deployments/{id}");

    view! {
        <li class="bg-paper px-4 py-3.5">
            <a href=href class="flex flex-wrap items-baseline gap-x-6 gap-y-1">
                <div class="min-w-[16rem] flex-1">
                    <span class="block text-[0.9375rem] font-semibold">
                        {project}<span class="text-ink-faint">" / "{environment}</span>
                    </span>
                    <span class="block text-sm text-ink-faint">
                        {branch}" · "{commit}" — "{message}
                    </span>
                </div>
                <Status status=status framework=framework/>
                <span class="text-sm text-ink-faint">{trigger}</span>
            </a>
            {failure.map(|reason| view! {
                <p class="mt-1.5 max-w-[70ch] text-[0.8125rem] text-fail">{reason}</p>
            })}
        </li>
    }
}

#[component]
pub fn DeploymentDetailPage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Deployments>
            <ConsolePage
                title="payments-api / production"
                back_href="/northstar/deployments"
                back_label="All deployments"
                actions=Box::new(|| view! { <Status status="building"/> }.into_any())
            >
                <dl
                    class="rule mt-6 grid max-w-2xl grid-cols-[auto_1fr] gap-x-6 gap-y-2 pt-5 text-base"
                    data-figures
                >
                    <dt class="text-ink-soft">"Repository"</dt>
                    <dd>"northstar/payments-api"</dd>

                    <dt class="text-ink-soft">"Branch"</dt>
                    <dd>"main"</dd>

                    <dt class="text-ink-soft">"Commit"</dt>
                    <dd>
                        <code>"816bd30af10c"</code>
                        <span class="text-ink-soft">" — Add settlement reconciliation"</span>
                    </dd>

                    <dt class="text-ink-soft">"Detected"</dt>
                    <dd>
                        "node"<span class="text-ink-faint">" via nixpacks"</span>
                    </dd>

                    <dt class="text-ink-soft">"Image"</dt>
                    <dd class="break-all">
                        <code class="text-sm">
                            "sha256:918ce8733c9a02dd13a5678e05594439a9cc4e36ea87079442a39aa27f90c6e4"
                        </code>
                    </dd>
                </dl>

                <h2 class="mt-10 text-2xl">"Build log"</h2>
                <div class="mt-4">
                    <div class="plate bg-paper">
                        <div class="max-h-[32rem] overflow-y-auto p-4">
                            <ol class="space-y-0.5">
                                <LogLine stream="platform" text="Cloning northstar/payments-api at 816bd30"/>
                                <LogLine stream="stdout" text="Detected Node.js 22 and pnpm"/>
                                <LogLine stream="stdout" text="$ pnpm install --frozen-lockfile"/>
                                <LogLine stream="stdout" text="Packages: +284"/>
                                <LogLine stream="stdout" text="$ pnpm run build"/>
                                <LogLine stream="stdout" text="> payments-api@1.8.0 build"/>
                                <LogLine stream="stdout" text="> tsc -p tsconfig.build.json"/>
                                <LogLine stream="platform" text="Packaging image for accra-1"/>
                            </ol>
                            <div></div>
                        </div>
                    </div>
                    <div class="mt-2 flex items-baseline gap-4 text-sm text-ink-faint">
                        <span>"8 lines"</span>
                        <span class="text-cedi">"live"</span>
                    </div>
                </div>
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn LogLine(stream: &'static str, text: &'static str) -> impl IntoView {
    let class = match stream {
        "platform" => "whitespace-pre-wrap break-words text-sm leading-relaxed text-work",
        "stderr" => "whitespace-pre-wrap break-words text-sm leading-relaxed text-charge",
        _ => "whitespace-pre-wrap break-words text-sm leading-relaxed text-ink",
    };

    view! { <li class=class>{text}</li> }
}
