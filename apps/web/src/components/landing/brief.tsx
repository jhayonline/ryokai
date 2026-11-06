"use client";

/**
 * Where both kinds of visitor land.
 *
 * One form, two readings of it. A developer deploying a side project and a team
 * moving a production service want different questions asked, and the toggle changes
 * the questions rather than sending them to two different pages that both say
 * "contact us".
 *
 * The fields are underlined rather than boxed because a box on a dark panel needs a
 * fill to be visible, and a form of filled boxes is a tax return.
 */

import { useState } from "react";
import { Arrow, Stroke } from "./marks.tsx";

const SHAPES = [
  "Web app",
  "API",
  "Background jobs",
  "Database-backed",
  "Something else",
];

export function Brief() {
  const [team, setTeam] = useState(false);
  const [shape, setShape] = useState("Web app");

  return (
    <section
      id="start"
      className="rx-dark rx-screen rx-band"
      style={{ scrollMarginTop: "5rem" }}
    >
      <div className="rx-shell">
        <div className="rx-brief">
          <div>
            <h2 className="rx-headline">
              Start a{" "}
              <span className="rx-stroke">
                deploy
                <Stroke />
              </span>
            </h2>

            <p className="rx-lede" style={{ marginTop: "2rem" }}>
              Developers and teams both start here. We read every one of these and
              reply within two working days.
            </p>

            <div className="rx-switch" role="group" aria-label="Who is asking">
              <button type="button" aria-pressed={!team} onClick={() => setTeam(false)}>
                I'm a developer
              </button>
              <button type="button" aria-pressed={team} onClick={() => setTeam(true)}>
                I'm a team
              </button>
            </div>
          </div>

          <form
            className="rx-form"
            onSubmit={(event) => {
              // Nothing to submit to yet. Swallowing the navigation is better than
              // letting the page reload and quietly lose what somebody typed.
              event.preventDefault();
            }}
          >
            <div className="rx-form__pair">
              <label className="rx-field">
                <span>Your name *</span>
                <input name="name" required autoComplete="name" />
              </label>
              <label className="rx-field">
                <span>{team ? "Company *" : "Project *"}</span>
                <input
                  name="organisation"
                  required
                  autoComplete={team ? "organization" : "off"}
                />
              </label>
            </div>

            <div className="rx-form__pair">
              <label className="rx-field">
                <span>Work email *</span>
                <input name="email" type="email" required autoComplete="email" />
              </label>
              <label className="rx-field">
                <span>Phone / WhatsApp</span>
                <input name="phone" type="tel" autoComplete="tel" />
              </label>
            </div>

            <div className="rx-form__pair">
              <label className="rx-field">
                <span>{team ? "Monthly budget" : "Monthly spend you expect"}</span>
                <select name="budget" defaultValue="">
                  <option value="" disabled>
                    Select a range
                  </option>
                  <option>Under ₵100</option>
                  <option>₵100 – ₵500</option>
                  <option>₵500 – ₵2,000</option>
                  <option>Over ₵2,000</option>
                  <option>Not sure yet</option>
                </select>
              </label>
              <label className="rx-field">
                <span>Going live</span>
                <select name="timeline" defaultValue="">
                  <option value="" disabled>
                    When do you want it running?
                  </option>
                  <option>This week</option>
                  <option>This month</option>
                  <option>This quarter</option>
                  <option>Just looking</option>
                </select>
              </label>
            </div>

            <div className="rx-field">
              <span>What are you deploying?</span>
              <div className="rx-choices">
                {SHAPES.map((option) => (
                  <button
                    key={option}
                    type="button"
                    aria-pressed={shape === option}
                    onClick={() => setShape(option)}
                  >
                    {option}
                  </button>
                ))}
              </div>
            </div>

            <label className="rx-field">
              <span>Anything else</span>
              <textarea
                name="detail"
                placeholder="Framework, database, where your users are…"
              />
            </label>

            <label className="rx-consent">
              <input type="checkbox" name="consent" required />
              <span>
                Ryokai can contact me about this. We use these details to reply and for
                nothing else.
              </span>
            </label>

            <button type="submit" className="rx-btn" style={{ justifySelf: "start" }}>
              Send it
              <Arrow />
            </button>
          </form>
        </div>
      </div>
    </section>
  );
}
