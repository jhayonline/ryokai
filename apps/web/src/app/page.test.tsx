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
    expect(markup).toContain("Release ready");
    expect(markup).toContain("ama-studio.vercel.app");
    expect(markup).toContain("From commit to customer");
    expect(markup).toContain("Infrastructure that stays nearby");
    expect(markup).toContain("A wallet with a hard edge");
    expect(markup).toContain("Ready when your repository is");
  });
});
