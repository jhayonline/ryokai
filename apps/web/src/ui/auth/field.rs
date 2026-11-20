use leptos::prelude::*;

/// The account form field. The markup matches the reference UI; the problem message
/// is reactive so a failed submission can mark the field without a reload.
#[component]
pub(super) fn Field(
    label: &'static str,
    name: &'static str,
    #[prop(optional)] input_type: Option<&'static str>,
    #[prop(optional)] autocomplete: Option<&'static str>,
    #[prop(optional)] hint: Option<&'static str>,
    #[prop(optional, into)] problem: MaybeProp<String>,
    #[prop(optional)] required: bool,
) -> impl IntoView {
    let problem_id = format!("{name}-problem");
    let hint_id = format!("{name}-hint");
    let described_by = {
        let problem_id = problem_id.clone();
        let hint_id = hint_id.clone();
        move || {
            if problem.get().is_some() {
                Some(problem_id.clone())
            } else {
                hint.map(|_| hint_id.clone())
            }
        }
    };

    view! {
        <label class="rx-input" for=name data-wrong=move || problem.get().map(|_| "")>
            <span>{label}</span>

            <input
                id=name
                name=name
                type=input_type
                autocomplete=autocomplete
                required=required
                aria-invalid=move || problem.get().is_some()
                aria-describedby=described_by
            />

            {move || {
                hint.filter(|_| problem.get().is_none())
                    .map(|copy| {
                        view! { <span id=hint_id.clone() class="rx-input__note">{copy}</span> }
                    })
            }}

            {move || {
                problem
                    .get()
                    .map(|copy| {
                        view! { <span id=problem_id.clone() class="rx-input__wrong">{copy}</span> }
                    })
            }}
        </label>
    }
}

#[component]
pub(super) fn Submit(
    label: &'static str,
    #[prop(optional, into)] pending: Signal<bool>,
) -> impl IntoView {
    view! {
        <button type="submit" class="rx-submit" disabled=move || pending.get()>{label}</button>
    }
}
