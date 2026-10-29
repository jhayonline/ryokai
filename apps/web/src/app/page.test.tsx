import { describe, expect, test } from "bun:test";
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
describe("public landing page", () => {
  const markup = renderToStaticMarkup(<Home />);

  test("states both halves of the promise", () => {
    expect(markup).toContain("Deploy from GitHub");
    expect(markup).toContain("Billed in cedis");
    expect(markup).toContain("Accra");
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
    expect(markup).toContain("Storage keeps charging while you sleep");
    expect(markup).toContain("still charging");
    expect(markup).toMatch(/keeps its disk and its database/);
  });

  test("names what is priced but not yet counted", () => {
    expect(markup).toContain("Priced, not yet counted");
    for (const rate of priceList().filter((entry) => !entry.metered)) {
      expect(markup).toContain(rate.price);
    }
  });

  test("offers the same action everywhere it asks for one", () => {
    // One verb for one outcome: the button says what happens, and says it the same
    // way in the masthead, the hero and the closing block.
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

  test("does not invent customers", () => {
    // There are none yet. A logo wall here would be the one thing a hosting company
    // cannot come back from.
    expect(markup).not.toMatch(/trusted by/i);
    expect(markup).not.toMatch(/customers love/i);
  });
});
