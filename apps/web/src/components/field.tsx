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
 * The message sits under the field it belongs to rather than in a summary at the
 * top, so a long form does not make you scroll to find out which box is wrong.
 *
 * Underlined rather than boxed, to match the brief form on the public page: a box on
 * a dark panel needs a fill to be visible at all, and a column of filled boxes is a
 * tax return.
 */
export function Field({ label, name, hint, problem, ...input }: FieldProps) {
  const describedBy =
    problem !== undefined
      ? `${name}-problem`
      : hint !== undefined
        ? `${name}-hint`
        : undefined;

  return (
    <label className="rx-input" htmlFor={name} data-wrong={problem !== undefined ? "" : undefined}>
      <span>{label}</span>

      <input
        {...input}
        id={name}
        name={name}
        aria-invalid={problem !== undefined}
        aria-describedby={describedBy}
      />

      {hint !== undefined && problem === undefined && (
        <span id={`${name}-hint`} className="rx-input__note">
          {hint}
        </span>
      )}

      {problem !== undefined && (
        <span id={`${name}-problem`} className="rx-input__wrong">
          {problem}
        </span>
      )}
    </label>
  );
}

export function Submit({ children, busy }: { children: string; busy: boolean }) {
  return (
    <button type="submit" className="rx-submit" disabled={busy}>
      {busy ? "Working…" : children}
    </button>
  );
}

/** A failure that belongs to the form as a whole rather than to one field. */
export function FormProblem({ message }: { message: string | null }) {
  if (message === null) return null;

  return (
    <p role="alert" className="rx-alert">
      {message}
    </p>
  );
}
