use leptos::prelude::*;

/// A static rendering of the account form field used by the Next reference UI.
#[component]
pub(super) fn Field(
    label: &'static str,
    name: &'static str,
    #[prop(optional)] input_type: Option<&'static str>,
    #[prop(optional)] autocomplete: Option<&'static str>,
    #[prop(optional)] hint: Option<&'static str>,
    #[prop(optional)] problem: Option<&'static str>,
    #[prop(optional)] required: bool,
) -> impl IntoView {
    let described_by = if problem.is_some() {
        Some(format!("{name}-problem"))
    } else if hint.is_some() {
        Some(format!("{name}-hint"))
    } else {
        None
    };
    let problem_id = format!("{name}-problem");
    let hint_id = format!("{name}-hint");

    view! {
        <label class="rx-input" for=name data-wrong=problem.map(|_| "")>
            <span>{label}</span>

            <input
                id=name
                name=name
                type=input_type
                autocomplete=autocomplete
                required=required
                aria-invalid=problem.is_some()
                aria-describedby=described_by
            />

            {hint
                .filter(|_| problem.is_none())
                .map(|copy| view! { <span id=hint_id class="rx-input__note">{copy}</span> })}

            {problem
                .map(|copy| view! { <span id=problem_id class="rx-input__wrong">{copy}</span> })}
        </label>
    }
}

#[component]
pub(super) fn Submit(label: &'static str) -> impl IntoView {
    view! {
        <button type="submit" class="rx-submit">{label}</button>
    }
}
