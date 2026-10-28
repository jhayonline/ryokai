import { describe, expect, test } from "bun:test";
import { renderToStaticMarkup } from "react-dom/server";
import Home from "./page.tsx";

describe("public landing page", () => {
  test("makes Ryokai's local deployment promise and product proof visible", () => {
    const markup = renderToStaticMarkup(<Home />);

    expect(markup).toContain("Deploy from your repo.");
    expect(markup).toContain("Stay close");
    expect(markup).toContain("Accra, Ghana");
    expect(markup).toContain("GitHub repository");
    expect(markup).toContain("Cedi wallet");
  });
});
