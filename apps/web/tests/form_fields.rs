//! A form's fields become properties of the form, and hide its own. A field named
//! `remove` hides `form.remove()`, which is how a form is taken off the page: closing
//! one then stopped the whole app in the browser.

use std::{fs, path::Path};

/// What the app, or the browser code it is built on, may call on a form.
const FORM_FUNCTIONS: [&str; 24] = [
    "after",
    "append",
    "before",
    "blur",
    "click",
    "cloneNode",
    "closest",
    "contains",
    "focus",
    "getAttribute",
    "hasAttribute",
    "insertBefore",
    "matches",
    "prepend",
    "querySelector",
    "querySelectorAll",
    "remove",
    "removeAttribute",
    "removeChild",
    "replaceWith",
    "requestSubmit",
    "reset",
    "setAttribute",
    "submit",
];

fn check(directory: &Path, seen: &mut usize) {
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            check(&path, seen);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            let source = fs::read_to_string(&path).unwrap();
            for name in source.split(" name=\"").skip(1) {
                let name = name.split('"').next().unwrap();
                *seen += 1;
                assert!(
                    !FORM_FUNCTIONS.contains(&name),
                    "{}: a field named `{name}` hides the form's own `{name}`",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn no_field_hides_a_function_of_its_form() {
    let mut seen = 0;
    check(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui"),
        &mut seen,
    );
    assert!(seen > 50, "only {seen} fields were found");
}
