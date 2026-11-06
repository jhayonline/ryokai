/**
 * The questions people actually ask, answered.
 *
 * This is where a grid of customer quotes would go, and there are no customers yet.
 * Inventing eight of them — names, job titles, faces — is the one thing a hosting
 * company cannot come back from, so the cards carry the real questions a developer
 * asks before signing up and the answers they are owed.
 *
 * It is a better section for it. A new platform has no social proof to show; what it
 * has is what it will be held to, and every answer below is checkable against
 * something else on this page.
 */

import { TECH_MARKS, type TechKey } from "./tech-marks.ts";

interface Answer {
  readonly question: string;
  readonly answer: string;
  readonly topic: string;
  /** The two dark cards carry the mark of the thing they are about. */
  readonly mark?: TechKey;
}

const ANSWERS: readonly Answer[] = [
  {
    question: "Do I have to write a Dockerfile?",
    answer:
      "No, and there is no pipeline to maintain either. We read the repository and tell you what we found — a Django app gets Gunicorn and a port — and you approve that plan before anything runs.",
    topic: "Nothing to configure",
    mark: "django",
  },
  {
    question: "What happens to the bill when nobody is using my app?",
    answer:
      "Compute stops the minute the last request does. The disk and the database do not — they keep charging at the storage rate. That is the whole catch and it is in the table above, not in a footnote.",
    topic: "Metered by the minute",
  },
  {
    question: "Can I pay without a card?",
    answer:
      "MTN MoMo, Telecel Cash or AT Money. The wallet is prepaid rather than a card on file, so the worst a bad month can cost you is what you put in it.",
    topic: "Paid in cedis",
  },
  {
    question: "Will it work with my stack?",
    answer:
      "Twelve frameworks are detected on sight, from Next.js and Bun to Django, Rails, Laravel, Go and Phoenix. If yours starts on a port we hand it, it runs.",
    topic: "Twelve frameworks",
    mark: "bun",
  },
  {
    question: "How long does the first request after a sleep wait?",
    answer:
      "We publish the measured figure and the number of wakes it came from. When there have not been enough wakes to mean anything, the table says that instead of guessing.",
    topic: "Measured, not claimed",
  },
  {
    question: "Where does my application actually run?",
    answer:
      "Accra. One region, close to your users, rather than a continent away with a CDN in front of it pretending otherwise.",
    topic: "accra-1",
  },
  {
    question: "What if a deploy breaks production?",
    answer:
      "Every release is an image we keep. Going back to the one that worked promotes something you already have instead of building it again and hoping.",
    topic: "Immutable releases",
  },
  {
    question: "Who do I talk to when something is wrong?",
    answer:
      "Somebody in Accra, in your timezone, who can read the same logs you can. We reply to the form below within two working days.",
    topic: "hello@ryokai.gh",
  },
];

export function Answers() {
  return (
    <section className="rx-light rx-band rx-answers__section">
      <div className="rx-shell">
        <h2 className="rx-answers__title">
          Straight answers to the questions
          <br />
          people ask before they sign up
        </h2>

        <div className="rx-answers">
          {ANSWERS.map((item) => (
            <article
              key={item.topic}
              className="rx-say"
              data-dark={item.mark !== undefined ? "" : undefined}
            >
              {item.mark !== undefined && (
                <span className="rx-say__mark">
                  <svg
                    width="28"
                    height="28"
                    viewBox="0 0 24 24"
                    role="img"
                    aria-label={TECH_MARKS[item.mark].title}
                  >
                    <path d={TECH_MARKS[item.mark].path} fill="currentColor" />
                  </svg>
                </span>
              )}

              <p className="rx-say__q">{item.question}</p>
              <p className="rx-say__a">{item.answer}</p>

              {/*
                Where the reference puts a face and a job title. Every answer here is
                said by the same party, so the stamp is the same on each one — which
                is the honest version of an attribution row.
              */}
              <div className="rx-say__by">
                <span>
                  <b>Ryokai</b>
                  {item.topic}
                </span>
                <span className="rx-say__tile" aria-hidden="true">
                  R
                </span>
              </div>
            </article>
          ))}
        </div>
      </div>
    </section>
  );
}
