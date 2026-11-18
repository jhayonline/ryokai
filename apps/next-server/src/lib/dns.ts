/**
 * The DNS records a customer has to add, worked out for the name they typed.
 *
 * This is the whole of custom domains from a customer's side. Everything else the
 * platform does is invisible to them; this is the bit they have to get right in
 * somebody else's control panel, usually once, usually without help.
 *
 * So the records are produced exactly as they go in — host, type, value — rather than
 * described in prose. "Create a CNAME for your subdomain pointing at us" is where
 * support tickets come from.
 */

/**
 * Suffixes under which a name is still somebody's apex.
 *
 * `example.com` is obviously an apex and `www.example.com` obviously is not, which a
 * label count gets right. `mystore.com.gh` is an apex with three labels, which a
 * label count gets wrong — and `.com.gh` is where a great many Ghanaian businesses
 * actually sit, so this is the common case locally rather than an edge one.
 *
 * Not the full public suffix list. That is a megabyte that changes weekly, and
 * carrying it to answer one question would mean shipping and updating it forever. The
 * entries here are the Ghanaian second-level domains and the handful of foreign ones
 * a Ghanaian business plausibly holds; anything missing degrades to treating an apex
 * as a subdomain, which produces a CNAME instruction the registrar will refuse rather
 * than a wrong record that silently half-works.
 */
const MULTI_LABEL_SUFFIXES = new Set([
  // Ghana's second-level domains.
  "com.gh",
  "org.gh",
  "edu.gh",
  "gov.gh",
  "net.gh",
  "mil.gh",
  // Foreign suffixes common enough to be worth getting right.
  "co.uk",
  "org.uk",
  "me.uk",
  "com.ng",
  "co.za",
  "com.au",
  "co.ke",
]);

/** Normalises what somebody typed into what the database will accept. */
export function tidy(input: string): string {
  return input
    .trim()
    .toLowerCase()
    // Pasted from a browser, often with a scheme and a path attached.
    .replace(/^[a-z]+:\/\//, "")
    .replace(/\/.*$/, "")
    // A port is never part of a hostname claim, and a trailing dot is a DNS detail
    // that belongs in a zone file rather than in a form.
    .replace(/:\d+$/, "")
    .replace(/\.$/, "");
}

/**
 * Whether this name is the top of its own zone.
 *
 * An apex cannot hold a CNAME — the record type is forbidden alongside the SOA and NS
 * records every zone root carries — which is the single fact that makes custom
 * domains awkward, and the reason apex and subdomain get different instructions.
 */
export function isApex(hostname: string): boolean {
  const labels = hostname.split(".");

  if (labels.length < 2) return false;

  const lastTwo = labels.slice(-2).join(".");

  return MULTI_LABEL_SUFFIXES.has(lastTwo) ? labels.length === 3 : labels.length === 2;
}

/** The label a record goes against, as registrar panels ask for it. */
export function hostLabel(hostname: string): string {
  if (isApex(hostname)) return "@";

  const labels = hostname.split(".");
  const suffixLabels = MULTI_LABEL_SUFFIXES.has(labels.slice(-2).join(".")) ? 3 : 2;

  return labels.slice(0, labels.length - suffixLabels).join(".");
}

export interface DnsRecord {
  readonly type: "TXT" | "CNAME" | "A";
  /** What goes in the panel's "host", "name" or "label" field. */
  readonly host: string;
  readonly value: string;
  /** Why this record exists, in one line, for the customer rather than for us. */
  readonly purpose: string;
}

export interface DnsTarget {
  /** What a subdomain is pointed at. */
  readonly cname: string;
  /** What an apex is pointed at, because an apex cannot hold a CNAME. */
  readonly addresses: readonly string[];
}

/**
 * Everything the customer has to add, in order.
 *
 * Verification first, because it is the one that can be done immediately and the one
 * whose absence blocks everything else. The routing record second: adding it before
 * the domain is verified is harmless but produces a period where the name resolves
 * here and the platform will not answer for it, which looks like a fault.
 */
export function recordsFor(
  hostname: string,
  token: string,
  target: DnsTarget,
): readonly DnsRecord[] {
  const label = hostLabel(hostname);

  const challengeHost = label === "@" ? "_ryokai-challenge" : `_ryokai-challenge.${label}`;

  const verification: DnsRecord = {
    type: "TXT",
    host: challengeHost,
    value: token,
    purpose: "Proves the domain is yours. Ryokai will not serve a name without it.",
  };

  if (!isApex(hostname)) {
    return [
      verification,
      {
        type: "CNAME",
        host: label,
        value: target.cname,
        purpose: "Sends visitors to Ryokai.",
      },
    ];
  }

  // An apex gets addresses. Some registrars offer ALIAS or ANAME records that behave
  // like a CNAME at the root and would be tidier, but most of the ones used locally
  // do not — and an instruction that only works at some registrars is worse than one
  // that works everywhere.
  return [
    verification,
    ...target.addresses.map((address) => ({
      type: "A" as const,
      host: "@",
      value: address,
      purpose: "Sends visitors to Ryokai.",
    })),
  ];
}

export interface RegistrarNote {
  readonly registrar: string;
  readonly note: string;
}

/**
 * The things that actually go wrong, per registrar.
 *
 * Deliberately not click-paths. Control panels are redesigned and a stale set of
 * instructions is worse than none, because somebody follows it and concludes the
 * platform is broken. These are constraints instead — true for as long as the
 * registrar behaves the way it does, and enough to get somebody unstuck.
 */
export function registrarNotes(hostname: string): readonly RegistrarNote[] {
  const apex = isApex(hostname);

  const notes: RegistrarNote[] = [
    {
      registrar: "Cloudflare",
      note:
        "Set the record to DNS only, not Proxied. A proxied record means Cloudflare " +
        "answers for your domain instead of Ryokai, so the certificate never issues " +
        "and visitors get Cloudflare's error page rather than your application.",
    },
    {
      registrar: "Any registrar",
      note:
        "Leave the TTL at its default. A long TTL does not break anything, but it is " +
        "how long you wait if you mistype the record.",
    },
  ];

  if (apex) {
    notes.push({
      registrar: "Any registrar",
      note:
        "A domain's root cannot hold a CNAME — DNS forbids it — which is why the " +
        "records above are A records. If your registrar offers ALIAS or ANAME you may " +
        "use that instead, but the A records work everywhere.",
    });
  }

  if (hostname.endsWith(".gh")) {
    notes.push({
      registrar: "Ghana Dot Com and .gh resellers",
      note:
        "Some .gh panels add the domain to whatever you type in the host field, so " +
        "entering the full name produces a record for the name twice over. If your " +
        "panel shows the domain beside the field, put in only the part shown above.",
    });
  }

  return notes;
}

/**
 * The `www` counterpart of an apex, or the apex of a `www`.
 *
 * Offered because almost nobody wants only one of them, and a customer who sets up
 * `example.com` and discovers six weeks later that `www.example.com` goes nowhere
 * will reasonably call that a fault.
 */
export function counterpart(hostname: string): string | null {
  if (isApex(hostname)) return `www.${hostname}`;

  const labels = hostname.split(".");

  if (labels[0] !== "www") return null;

  const rest = labels.slice(1).join(".");

  return isApex(rest) ? rest : null;
}
