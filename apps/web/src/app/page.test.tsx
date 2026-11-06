import { describe, expect, test } from "bun:test";

// The page reads the published cold-start figures, so this test needs the development
// database like the others that touch one. Everything else on the page is a constant.
//
// The rest are here because the environment is validated as a whole on first use
// rather than field by field. This page needs none of what they unlock; it needs the
// one connection they are checked alongside.
process.env["DATABASE_URL"] ??= "postgresql://ryokai_app:ryokai@127.0.0.1:55432/ryokai";
process.env["REDIS_URL"] ??= "redis://127.0.0.1:56379";
process.env["RYOKAI_SECRET_KEY"] ??= Buffer.alloc(32, 7).toString("base64");
process.env["TOKEN_SIGNING_KEY"] ??= Buffer.alloc(32, 7).toString("base64");
process.env["APP_ORIGIN"] ??= "http://localhost:3000";

import { renderToStaticMarkup } from "react-dom/server";
import { priceList } from "@/lib/money.ts";
import Home from "./page.tsx";

/**
 * What the landing page has to say.
 *
 * Asserted on meaning rather than on wording wherever possible: a copy edit should
 * not break a test, but losing the price list, the region, or the sentence admitting
 * that storage keeps charging should.
 */
// Rendered once, at the top level, because the page is async: it reads the published
// cold-start figures. A price is a constant somebody decided; a wake latency is
// whatever the measurements say, so the one number on this page that cannot be a
// constant is the honest one.
const markup = renderToStaticMarkup(await Home());

describe("public landing page", () => {

  test("states both halves of the promise", () => {
    // Where it runs, and what that does to the bill. The headline carries the first
    // half and the hero's second sentence the other.
    expect(markup).toContain("Your code");
    expect(markup).toContain("region.");
    expect(markup).toContain("Accra");
    expect(markup).toMatch(/stops charging for compute/);
  });

  test("quotes the real rates rather than its own", () => {
    // The page reads the generated price list, so a reprice reaches marketing without
    // anyone remembering to edit it. If these ever diverge, one of them is lying to a
    // customer about money.
    for (const rate of priceList().filter((entry) => entry.metered)) {
      expect(markup).toContain(rate.price);
    }
  });

  test("admits what keeps charging while an application sleeps", () => {
    // The uncomfortable half of scale-to-zero. A page that only shows the ₵0.00 is
    // selling something the bill will not match.
    expect(markup).toMatch(/keeps its disk and its database/);
    expect(markup).toMatch(/charging at the storage rate/);
    // And the rate table has to say so row by row, not only in the prose.
    expect(markup).toContain("charged");
  });

  test("names what is priced but not yet counted", () => {
    expect(markup).toContain("Priced, not yet counted");
    for (const rate of priceList().filter((entry) => !entry.metered)) {
      expect(markup).toContain(rate.price);
    }
  });

  test("offers the same action everywhere it asks for one", () => {
    // One verb for one outcome: the button says what happens, and says it the same
    // way in the menu, the hero and the footer.
    const starts = markup.match(/Start deploying/g) ?? [];
    expect(starts.length).toBeGreaterThanOrEqual(3);
  });

  test("does not read as mobile money only", () => {
    // The product is for Ghanaian developers, and plenty of them keep their money in
    // a bank rather than on a phone. A landing page that names only the three
    // networks tells those people this is not for them, which was true of this page
    // until the channels were widened.
    expect(markup).toMatch(/MTN MoMo/);
    expect(markup).toMatch(/bank/i);
    expect(markup).toMatch(/Visa or Mastercard/);
  });

  test("says what waking costs, or says it does not know yet", () => {
    // The claim is the point of scale-to-zero and the one every competitor makes
    // without evidence. Either a measured table or an admission that there is not
    // enough data — never a confident figure with no wakes behind it.
    expect(markup).toContain("The first request after a sleep waits.");

    const published = markup.includes("Not enough wakes measured yet");
    const measured = markup.includes("Slowest 5%");
    expect(published || measured).toBe(true);
  });

  test("does not invent customers", () => {
    // There are none yet. A logo wall here would be the one thing a hosting company
    // cannot come back from, so the reel shows the three stages of a deploy and the
    // marquee shows frameworks.
    expect(markup).not.toMatch(/trusted by/i);
    expect(markup).not.toMatch(/customers love/i);
    expect(markup).toContain("How a deploy goes");

    // The answers grid is where a wall of customer quotes would sit. It carries the
    // questions people ask instead, so nothing in it should read as attribution to
    // a person who does not exist.
    expect(markup).not.toMatch(/Founder,|Co-founder,|CEO,/);
    expect(markup).toContain("Straight answers");
  });

  test("renders every exhibit, not only the open one", () => {
    // The reasons are a pinned sequence. A panel that exists only after the reader
    // has scrolled is invisible to anything that indexes the page, so all four are
    // in the markup and the ones not on top are faded out.
    expect(markup).toMatch(/id="rx-panel-config"/);
    expect(markup).toMatch(/id="rx-panel-cedis"/);
    expect(markup).toMatch(/id="rx-panel-live"/);
    expect(markup).toMatch(/id="rx-panel-plain"/);
  });

  test("opens on the first exhibit before any script runs", () => {
    // The four panels are stacked in one grid cell and only the one carrying data-on
    // is visible. If the server rendered none of them, a reader without JavaScript
    // would be looking at an empty card; if it rendered two, they would overlap.
    const open = markup.match(/data-on=""/g) ?? [];
    expect(open.length).toBe(1);
  });
});
