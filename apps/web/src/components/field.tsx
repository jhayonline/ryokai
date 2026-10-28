import type { InputHTMLAttributes } from "react";

interface FieldProps extends InputHTMLAttributes<HTMLInputElement> {
  readonly label: string;
  readonly name: string;
  readonly hint?: string;
  readonly problem?: string | undefined;
}

/**
 * A labelled input with its problem attached.
 *
 * The message sits under the field it belongs to rather than in a summary at the top,
 * so a long form does not make you scroll to find out which box is wrong.
 */
export function Field({ label, name, hint, problem, ...input }: FieldProps) {
  const describedBy = problem !== undefined ? `${name}-problem` : hint !== undefined ? `${name}-hint` : undefined;

  return (
    <div className="mt-5">
      <label htmlFor={name} className="block text-[0.9375rem] font-medium">
        {label}
      </label>

      {hint !== undefined && problem === undefined && (
        <p id={`${name}-hint`} className="mt-1 text-sm text-ink-faint">
          {hint}
        </p>
      )}

      <input
        {...input}
        id={name}
        name={name}
        aria-invalid={problem !== undefined}
        aria-describedby={describedBy}
        className={`mt-2 w-full rounded-lg border bg-paper px-3.5 py-2.5 text-base text-ink transition-colors placeholder:text-ink-faint focus:outline-none focus-visible:border-cedi ${
          problem === undefined ? "border-rule hover:border-ink-faint" : "border-charge"
        }`}
      />

      {problem !== undefined && (
        <p id={`${name}-problem`} className="mt-1.5 text-sm text-charge">
          {problem}
        </p>
      )}
    </div>
  );
}

export function Submit({ children, busy }: { children: string; busy: boolean }) {
  return (
    <button
      type="submit"
      disabled={busy}
      className="btn btn--solid mt-7 h-11 w-full disabled:border-ink-faint disabled:bg-ink-faint"
    >
      {busy ? "Working…" : children}
    </button>
  );
}

/** A failure that belongs to the form as a whole rather than to one field. */
export function FormProblem({ message }: { message: string | null }) {
  if (message === null) return null;

  return (
    <p
      role="alert"
      className="mt-5 rounded-lg border border-charge/30 bg-charge-wash px-3.5 py-2.5 text-[0.9375rem] text-charge"
    >
      {message}
    </p>
  );
}
