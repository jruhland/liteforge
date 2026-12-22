/**
 * Client & SSR URL, search-parameter, JSON-LD, and HTML safety helpers.
 *
 * Defense-in-depth alongside server-side allowlist sanitization and CSP:
 * - Prevents script/control-char injection via URL query strings (`?q=...`, `?zone=...`)
 * - Blocks open redirects (`//evil.com`, `/\evil.com`) and dangerous URL schemes
 *   (`javascript:`, `data:`, `vbscript:`, `file:`)
 * - Escapes `<`, `>`, `&`, U+2028, U+2029 inside inline `<script type="application/ld+json">`
 */

const CONTROL_AND_BIDI_RE =
  /[\u0000-\u001F\u007F-\u009F\u200B-\u200F\u202A-\u202E\u2066-\u2069\uFEFF]/g;

/**
 * Sanitizes untrusted URL bar query text (search terms, zone filters, tags).
 * Strips control/bidi spoofing characters, collapses whitespace, and caps length.
 */
export function sanitizeSearchText(raw: unknown, maxLen = 120): string {
  if (typeof raw !== "string") return "";
  return raw
    .replace(CONTROL_AND_BIDI_RE, "")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, maxLen);
}

/**
 * Validates a relative in-app path (rejecting protocol-relative `//`, backslashes,
 * control characters, and angle brackets/quotes).
 */
export function safeInternalPath(raw: unknown, fallback = "/"): string {
  if (typeof raw !== "string") return fallback;
  const cleaned = raw.replace(CONTROL_AND_BIDI_RE, "").trim();
  if (
    !cleaned ||
    cleaned.length > 512 ||
    !cleaned.startsWith("/") ||
    cleaned.startsWith("//") ||
    cleaned.includes("\\") ||
    /[<>"']/.test(cleaned)
  ) {
    return fallback;
  }
  return cleaned;
}

/**
 * Validates an external `https://` or `http://` URL (rejecting `javascript:`, `data:`,
 * `vbscript:`, protocol-relative `//`, and control characters).
 */
export function safeExternalHref(raw: unknown): string | undefined {
  if (typeof raw !== "string") return undefined;
  const cleaned = raw.replace(CONTROL_AND_BIDI_RE, "").trim();
  if (!cleaned || cleaned.length > 2048 || /\s/.test(cleaned)) return undefined;
  try {
    const parsed = new URL(cleaned);
    if (parsed.protocol === "https:" || parsed.protocol === "http:") {
      return parsed.href;
    }
  } catch {
    return undefined;
  }
  return undefined;
}

/**
 * Validates either a safe internal path (`/foo`) or a safe external `https://`/`http://` URL.
 */
export function safeLinkHref(raw: unknown): string | undefined {
  if (typeof raw !== "string") return undefined;
  const cleaned = raw.replace(CONTROL_AND_BIDI_RE, "").trim();
  if (!cleaned) return undefined;
  if (cleaned.startsWith("/")) {
    const internal = safeInternalPath(cleaned, "");
    return internal || undefined;
  }
  return safeExternalHref(cleaned);
}

/**
 * Serializes a JSON-LD object safely for `<script type="application/ld+json">` so
 * embedded strings can never break out via `</script>` or JS line separators.
 */
export function safeJsonLd(value: unknown): string {
  return JSON.stringify(value)
    .replace(/</g, "\\u003c")
    .replace(/>/g, "\\u003e")
    .replace(/&/g, "\\u0026")
    .replace(/\u2028/g, "\\u2028")
    .replace(/\u2029/g, "\\u2029");
}

const CLIENT_DROP_TAGS = new Set([
  "script",
  "style",
  "iframe",
  "object",
  "embed",
  "form",
  "svg",
  "math",
  "template",
  "noscript",
  "head",
  "title",
  "meta",
  "base",
  "link",
  "textarea",
  "select",
  "option",
  "input",
  "button",
  "audio",
  "video",
  "canvas",
]);

const CLIENT_ALLOWED_TAGS = new Set([
  "p",
  "br",
  "hr",
  "div",
  "span",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "strong",
  "b",
  "em",
  "i",
  "u",
  "s",
  "del",
  "ins",
  "code",
  "pre",
  "blockquote",
  "ul",
  "ol",
  "li",
  "table",
  "thead",
  "tbody",
  "tfoot",
  "tr",
  "th",
  "td",
  "a",
  "img",
  "details",
  "summary",
  "figure",
  "figcaption",
  "dl",
  "dt",
  "dd",
  "sup",
  "sub",
  "small",
  "mark",
]);

/**
 * Defense-in-depth client-side HTML allowlist sanitizer (works in both browser DOM
 * and Node SSR) for third-party HTML rendered via `dangerouslySetInnerHTML`.
 */
export function sanitizeClientHtml(raw: string): string {
  if (!raw) return "";
  if (typeof window === "undefined" || typeof DOMParser === "undefined") {
    // SSR fallback: server already ran Rust `sanitize_untrusted_html`, strip any
    // residual script/iframe/svg/event-handler patterns defensively.
    return raw
      .replace(/<\s*(script|style|iframe|object|embed|svg|math|form|meta|base|link)\b[^>]*>[\s\S]*?<\s*\/\s*\1\s*>/gi, "")
      .replace(/<\s*(script|style|iframe|object|embed|svg|math|form|meta|base|link)\b[^>]*\/?>/gi, "")
      .replace(/\s+on[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, "")
      .replace(/javascript\s*:/gi, "");
  }

  const parser = new DOMParser();
  const parsed = parser.parseFromString(raw, "text/html");
  const outDoc = document.implementation.createHTMLDocument("");
  const container = outDoc.createElement("div");

  const walk = (node: Node): Node | null => {
    if (node.nodeType === Node.TEXT_NODE) {
      return outDoc.createTextNode(node.textContent ?? "");
    }
    if (node.nodeType !== Node.ELEMENT_NODE) return null;
    const el = node as HTMLElement;
    const tag = el.tagName.toLowerCase();
    if (CLIENT_DROP_TAGS.has(tag)) return null;

    if (!CLIENT_ALLOWED_TAGS.has(tag)) {
      const frag = outDoc.createDocumentFragment();
      for (const child of Array.from(el.childNodes)) {
        const clean = walk(child);
        if (clean) frag.appendChild(clean);
      }
      return frag;
    }

    const cleanEl = outDoc.createElement(tag);
    if (tag === "a") {
      const safe = safeExternalHref(el.getAttribute("href"));
      if (safe) {
        cleanEl.setAttribute("href", safe);
        cleanEl.setAttribute("target", "_blank");
        cleanEl.setAttribute("rel", "noopener noreferrer");
      }
    } else if (tag === "img") {
      const safe = safeExternalHref(el.getAttribute("src"));
      if (!safe) return null;
      cleanEl.setAttribute("src", safe);
      cleanEl.setAttribute("loading", "lazy");
      const alt = el.getAttribute("alt");
      if (alt) cleanEl.setAttribute("alt", alt.slice(0, 200));
    } else if (tag === "th" || tag === "td") {
      for (const attr of ["colspan", "rowspan"] as const) {
        const n = Number(el.getAttribute(attr));
        if (Number.isInteger(n) && n >= 1 && n <= 32) {
          cleanEl.setAttribute(attr, String(n));
        }
      }
    }

    for (const child of Array.from(el.childNodes)) {
      const clean = walk(child);
      if (clean) cleanEl.appendChild(clean);
    }
    return cleanEl;
  };

  for (const child of Array.from(parsed.body.childNodes)) {
    const clean = walk(child);
    if (clean) container.appendChild(clean);
  }
  return container.innerHTML;
}
