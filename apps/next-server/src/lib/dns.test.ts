import { describe, expect, test } from "bun:test";
import { counterpart, hostLabel, isApex, recordsFor, registrarNotes, tidy } from "./dns.ts";

const TARGET = {
  cname: "ingress.ryokai.app",
  addresses: ["102.22.140.10", "102.22.140.11"],
};

describe("what a customer typed", () => {
  test("is tidied into what the database will accept", () => {
    // People paste what is in the address bar. Rejecting that and asking them to
    // retype it is a worse product than accepting it.
    expect(tidy("  HTTPS://Shop.Example.COM/pricing  ")).toBe("shop.example.com");
    expect(tidy("example.com.")).toBe("example.com");
    expect(tidy("example.com:8080")).toBe("example.com");
  });
});

describe("apex detection", () => {
  test("counts labels when the suffix is a single label", () => {
    expect(isApex("example.com")).toBe(true);
    expect(isApex("www.example.com")).toBe(false);
    expect(isApex("shop.staging.example.com")).toBe(false);
  });

  test("knows Ghana's second-level domains", () => {
    // The case that matters locally. A label count alone calls this a subdomain and
    // tells the customer to add a CNAME at their domain's root, which DNS forbids —
    // so they get a refusal from their registrar and no explanation.
    expect(isApex("mystore.com.gh")).toBe(true);
    expect(isApex("www.mystore.com.gh")).toBe(false);
    expect(isApex("university.edu.gh")).toBe(true);
    expect(isApex("ministry.gov.gh")).toBe(true);
  });

  test("knows the foreign suffixes a Ghanaian business plausibly holds", () => {
    expect(isApex("example.co.uk")).toBe(true);
    expect(isApex("www.example.co.uk")).toBe(false);
    expect(isApex("example.com.ng")).toBe(true);
  });

  test("treats an unknown multi-label suffix as a subdomain", () => {
    // The safe direction to be wrong in. A CNAME instruction at a real apex is
    // refused by the registrar, which is visible; an A record instruction at a real
    // subdomain would half-work and break the next time the address changed.
    expect(isApex("example.unknown.invalid")).toBe(false);
  });
});

describe("the host field", () => {
  test("is an at sign for an apex, whatever the suffix", () => {
    expect(hostLabel("example.com")).toBe("@");
    expect(hostLabel("mystore.com.gh")).toBe("@");
  });

  test("is only the part the registrar is asking for", () => {
    // Panels append the domain themselves. A full hostname here produces a record
    // for `www.example.com.example.com`, which is the commonest DNS mistake there is.
    expect(hostLabel("www.example.com")).toBe("www");
    expect(hostLabel("shop.staging.example.com")).toBe("shop.staging");
    expect(hostLabel("www.mystore.com.gh")).toBe("www");
  });
});

describe("the records themselves", () => {
  test("a subdomain gets a CNAME and the proof", () => {
    const records = recordsFor("www.example.com", "tok-abc", TARGET);

    expect(records).toEqual([
      {
        type: "TXT",
        host: "_ryokai-challenge.www",
        value: "tok-abc",
        purpose: "Proves the domain is yours. Ryokai will not serve a name without it.",
      },
      {
        type: "CNAME",
        host: "www",
        value: "ingress.ryokai.app",
        purpose: "Sends visitors to Ryokai.",
      },
    ]);
  });

  test("an apex gets addresses instead, because a root cannot hold a CNAME", () => {
    const records = recordsFor("mystore.com.gh", "tok-abc", TARGET);

    expect(records.map((record) => record.type)).toEqual(["TXT", "A", "A"]);
    expect(records.filter((record) => record.type === "A").map((record) => record.value)).toEqual(
      TARGET.addresses,
    );
    expect(records[0]?.host).toBe("_ryokai-challenge");
  });

  test("verification comes first", () => {
    // It is the record that can be added immediately and the one whose absence blocks
    // everything else. Ordering is the instruction.
    for (const name of ["example.com", "www.example.com", "shop.com.gh"]) {
      expect(recordsFor(name, "t", TARGET)[0]?.type).toBe("TXT");
    }
  });

  test("the challenge host is scoped to the name being claimed", () => {
    // Two subdomains of one domain are two separate claims with two separate tokens,
    // so a single `_ryokai-challenge` at the root would let either claim satisfy the
    // other's proof.
    expect(recordsFor("shop.example.com", "t", TARGET)[0]?.host).toBe(
      "_ryokai-challenge.shop",
    );
    expect(recordsFor("www.example.com", "t", TARGET)[0]?.host).toBe("_ryokai-challenge.www");
  });
});

describe("the notes", () => {
  test("warn about Cloudflare's proxy, which breaks issuance silently", () => {
    const notes = registrarNotes("www.example.com");

    expect(notes.some((note) => note.registrar === "Cloudflare")).toBe(true);
    expect(notes.find((note) => note.registrar === "Cloudflare")?.note).toContain("DNS only");
  });

  test("explain the apex restriction only when it applies", () => {
    const apex = registrarNotes("example.com").map((note) => note.note).join(" ");
    const subdomain = registrarNotes("www.example.com").map((note) => note.note).join(" ");

    expect(apex).toContain("cannot hold a CNAME");
    expect(subdomain).not.toContain("cannot hold a CNAME");
  });

  test("say something specific for .gh domains", () => {
    const notes = registrarNotes("mystore.com.gh");

    expect(notes.some((note) => note.registrar.includes(".gh"))).toBe(true);
  });
});

describe("the other half nobody asks for until it is missing", () => {
  test("an apex suggests its www", () => {
    expect(counterpart("example.com")).toBe("www.example.com");
    expect(counterpart("mystore.com.gh")).toBe("www.mystore.com.gh");
  });

  test("a www suggests its apex", () => {
    expect(counterpart("www.example.com")).toBe("example.com");
    expect(counterpart("www.mystore.com.gh")).toBe("mystore.com.gh");
  });

  test("anything else suggests nothing", () => {
    // `shop.example.com` has no obvious partner, and inventing one would be the
    // platform guessing at what somebody meant.
    expect(counterpart("shop.example.com")).toBeNull();
    expect(counterpart("www.shop.example.com")).toBeNull();
  });
});
