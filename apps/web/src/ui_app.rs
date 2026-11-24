use leptos::prelude::*;
use leptos_meta::{Meta, Style, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    components::{Route, Router, Routes},
    path,
};

use crate::ui::{
    auth::{
        AcceptInvitationPage, ForgotPasswordPage, NoWorkspacePage, ResetPasswordPage, SignInPage,
        SignUpPage, VerifyEmailPage,
    },
    console::{
        AuditPage, BillingPage, DashboardPage, DatabasesPage, DeploymentDetailPage,
        DeploymentsPage, DomainsPage, GithubSetupPage, NewProjectPage, OverviewPage,
        ProjectDetailPage, ProjectTab, ProjectsPage, SettingsPage, TeamPage, UsagePage,
    },
    landing::LandingPage,
};

pub const UI_ROUTES: [&str; 20] = [
    "/",
    "/sign-in",
    "/sign-up",
    "/forgot-password",
    "/reset-password",
    "/verify-email",
    "/accept-invitation",
    "/dashboard",
    "/dashboard/no-workspace",
    "/dashboard/github/setup",
    "/:workspace",
    "/:workspace/new",
    "/:workspace/deployments",
    "/:workspace/deployments/:deployment_id",
    "/:workspace/projects/:project",
    "/:workspace/usage",
    "/:workspace/billing",
    "/:workspace/team",
    "/:workspace/settings",
    "/:workspace/audit",
];

#[component]
pub fn App() -> AnyView {
    provide_meta_context();

    view! {
        <Title text="Ryokai"/>
        <Meta
            name="description"
            content="Ryokai builds your repository, runs it close to your users in Accra, and stops charging for compute the moment it goes idle."
        />
        <Stylesheet id="ryokai-tailwind" href="/pkg/ryokai-web-ui.css"/>
        <Style id="ryokai-fonts">{crate::style::REFERENCE_FONT_BRIDGE}</Style>
        <Router>
            <Routes fallback=NotFoundPage>
                <Route path=path!("/") view=LandingPage/>
                <Route path=path!("/sign-in") view=SignInPage/>
                <Route path=path!("/sign-up") view=SignUpPage/>
                <Route path=path!("/forgot-password") view=ForgotPasswordPage/>
                <Route path=path!("/reset-password") view=ResetPasswordPage/>
                <Route path=path!("/verify-email") view=VerifyEmailPage/>
                <Route path=path!("/accept-invitation") view=AcceptInvitationPage/>
                <Route path=path!("/dashboard") view=DashboardPage/>
                <Route path=path!("/dashboard/no-workspace") view=NoWorkspacePage/>
                <Route path=path!("/dashboard/github/setup") view=GithubSetupPage/>
                <Route path=path!("/:workspace/new") view=NewProjectPage/>
                <Route path=path!("/:workspace/deployments") view=DeploymentsPage/>
                <Route
                    path=path!("/:workspace/deployments/:deployment_id")
                    view=DeploymentDetailPage
                />
                <Route path=path!("/:workspace/projects") view=ProjectsPage/>
                <Route
                    path=path!("/:workspace/projects/:project")
                    view=|| view! { <ProjectDetailPage tab=ProjectTab::Overview/> }
                />
                <Route
                    path=path!("/:workspace/projects/:project/deployments")
                    view=|| view! { <ProjectDetailPage tab=ProjectTab::Deployments/> }
                />
                <Route
                    path=path!("/:workspace/projects/:project/logs")
                    view=|| view! { <ProjectDetailPage tab=ProjectTab::Logs/> }
                />
                <Route
                    path=path!("/:workspace/projects/:project/settings")
                    view=|| view! { <ProjectDetailPage tab=ProjectTab::Settings/> }
                />
                <Route
                    path=path!("/:workspace/projects/:project/databases")
                    view=|| view! { <ProjectDetailPage tab=ProjectTab::Databases/> }
                />
                <Route path=path!("/:workspace/databases") view=DatabasesPage/>
                <Route path=path!("/:workspace/domains") view=DomainsPage/>
                <Route
                    path=path!("/:workspace/projects/:project/domains")
                    view=|| view! { <ProjectDetailPage tab=ProjectTab::Domains/> }
                />
                <Route path=path!("/:workspace/usage") view=UsagePage/>
                <Route path=path!("/:workspace/billing") view=BillingPage/>
                <Route path=path!("/:workspace/team") view=TeamPage/>
                <Route path=path!("/:workspace/settings") view=SettingsPage/>
                <Route path=path!("/:workspace/audit") view=AuditPage/>
                <Route path=path!("/:workspace") view=OverviewPage/>
            </Routes>
        </Router>
    }.into_any()
}

#[component]
fn NotFoundPage() -> impl IntoView {
    view! {
        <main class="lattice min-h-screen bg-paper text-ink">
            <div class="shell py-24">
                <p class="eyebrow">"404"</p>
                <h1 class="mt-4 text-title font-display">"Page not found"</h1>
                <a class="btn btn--solid mt-8" href="/">"Return home"</a>
            </div>
        </main>
    }
}
