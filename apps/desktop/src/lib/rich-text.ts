const ALLOWED_TAGS = new Set([
  "p",
  "br",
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
  "code",
  "pre",
  "blockquote",
  "ul",
  "ol",
  "li",
  "a",
  "img",
  "hr",
  "table",
  "thead",
  "tbody",
  "tr",
  "th",
  "td",
]);

const DROP_ENTIRELY = new Set([
  "script",
  "style",
  "iframe",
  "object",
  "embed",
  "form",
  "input",
  "button",
  "textarea",
  "select",
  "svg",
  "noscript",
]);

function escapeHtml(s: string): string {
  return s
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function isSafeUrl(url: string): boolean {
  const trimmed = url.trim();
  return /^https?:\/\//i.test(trimmed);
}

function unwrapCurseForgeLinkout(url: string): string {
  try {
    const parsed = new URL(url);
    if (
      parsed.hostname.endsWith("curseforge.com") &&
      parsed.pathname === "/linkout"
    ) {
      const remote = parsed.searchParams.get("remoteUrl");
      if (remote) {
        const decoded = decodeURIComponent(remote);
        if (isSafeUrl(decoded)) return decoded;
      }
    }
  } catch {
    // ignore invalid URL
  }
  return url;
}

function looksLikeHtml(input: string): boolean {
  return /<\/?(p|div|br|h[1-6]|ul|ol|li|a|img|strong|b|em|i|blockquote|pre|table)\b[^>]*>/i.test(
    input,
  );
}

function renderInlineMarkdown(line: string): string {
  const codeSpans: string[] = [];
  let out = line.replace(/`([^`]+)`/g, (_, code: string) => {
    const idx = codeSpans.length;
    codeSpans.push(`<code>${escapeHtml(code)}</code>`);
    return `\u0000CODE${idx}\u0000`;
  });

  out = escapeHtml(out);

  // Images: ![alt](url)
  out = out.replace(
    /!\[([^\]]*)\]\((https?:\/\/[^\s)]+)\)/g,
    (_, alt: string, url: string) =>
      `<img src="${url}" alt="${alt}" loading="lazy" />`,
  );

  // Links: [label](url)
  out = out.replace(
    /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g,
    (_, label: string, url: string) => `<a href="${url}">${label}</a>`,
  );

  // Bold, italic, strikethrough
  out = out.replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>");
  out = out.replace(/__([^_]+)__/g, "<strong>$1</strong>");
  out = out.replace(/~~([^~]+)~~/g, "<del>$1</del>");
  out = out.replace(/(^|[\s(])\*([^*\n]+)\*(?=[\s).,!?:;]|$)/g, "$1<em>$2</em>");

  // Bare URLs not already inside href="..." or src="..."
  out = out.replace(
    /(^|[\s(>])(https?:\/\/[^\s<)"']+)/g,
    (_, pre: string, url: string) => `${pre}<a href="${url}">${url}</a>`,
  );

  // Restore inline code spans
  out = out.replace(/\u0000CODE(\d+)\u0000/g, (_, idx: string) => {
    return codeSpans[Number(idx)] ?? "";
  });

  return out;
}

function markdownToHtml(md: string): string {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const out: string[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];

    // Fenced code block
    if (/^\s*```/.test(line)) {
      const buf: string[] = [];
      i++;
      while (i < lines.length && !/^\s*```/.test(lines[i])) {
        buf.push(lines[i]);
        i++;
      }
      i++; // skip closing fence
      out.push(`<pre><code>${escapeHtml(buf.join("\n"))}</code></pre>`);
      continue;
    }

    // Blank line
    if (!line.trim()) {
      i++;
      continue;
    }

    // Horizontal rule
    if (/^\s*([-*_])\1{2,}\s*$/.test(line)) {
      out.push("<hr />");
      i++;
      continue;
    }

    // Headings
    const heading = line.match(/^\s*(#{1,6})\s+(.+)$/);
    if (heading) {
      const level = heading[1].length;
      out.push(`<h${level}>${renderInlineMarkdown(heading[2].trim())}</h${level}>`);
      i++;
      continue;
    }

    // Blockquote
    if (/^\s*>\s?/.test(line)) {
      const buf: string[] = [];
      while (i < lines.length && /^\s*>\s?/.test(lines[i])) {
        buf.push(renderInlineMarkdown(lines[i].replace(/^\s*>\s?/, "")));
        i++;
      }
      out.push(`<blockquote>${buf.join("<br />")}</blockquote>`);
      continue;
    }

    // Unordered list
    if (/^\s*[-*+]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
        items.push(
          `<li>${renderInlineMarkdown(lines[i].replace(/^\s*[-*+]\s+/, ""))}</li>`,
        );
        i++;
      }
      out.push(`<ul>${items.join("")}</ul>`);
      continue;
    }

    // Ordered list
    if (/^\s*\d+\.\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
        items.push(
          `<li>${renderInlineMarkdown(lines[i].replace(/^\s*\d+\.\s+/, ""))}</li>`,
        );
        i++;
      }
      out.push(`<ol>${items.join("")}</ol>`);
      continue;
    }

    // Paragraph (collect consecutive plain lines)
    const para: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^\s*(```|#{1,6}\s|>\s?|[-*+]\s+|\d+\.\s+|([-*_])\2{2,}\s*$)/.test(
        lines[i],
      )
    ) {
      para.push(renderInlineMarkdown(lines[i]));
      i++;
    }
    if (para.length > 0) {
      out.push(`<p>${para.join("<br />")}</p>`);
    }
  }

  return out.join("\n");
}

function sanitizeNode(node: Node, doc: Document): Node | null {
  if (node.nodeType === Node.TEXT_NODE) {
    return doc.createTextNode(node.textContent ?? "");
  }
  if (node.nodeType !== Node.ELEMENT_NODE) {
    return null;
  }

  const el = node as HTMLElement;
  const tag = el.tagName.toLowerCase();

  if (DROP_ENTIRELY.has(tag)) {
    return null;
  }

  if (!ALLOWED_TAGS.has(tag)) {
    // Unwrap unknown container tags while keeping their sanitized children
    const frag = doc.createDocumentFragment();
    for (const child of Array.from(el.childNodes)) {
      const clean = sanitizeNode(child, doc);
      if (clean) frag.appendChild(clean);
    }
    return frag;
  }

  const cleanEl = doc.createElement(tag);

  if (tag === "a") {
    const rawHref = el.getAttribute("href") ?? "";
    const href = unwrapCurseForgeLinkout(rawHref);
    if (isSafeUrl(href)) {
      cleanEl.setAttribute("href", href);
      cleanEl.setAttribute("rel", "noopener noreferrer");
    }
  } else if (tag === "img") {
    const src = el.getAttribute("src") ?? "";
    if (!isSafeUrl(src)) {
      return null;
    }
    cleanEl.setAttribute("src", src);
    cleanEl.setAttribute("loading", "lazy");
    const alt = el.getAttribute("alt");
    if (alt) cleanEl.setAttribute("alt", alt);
  }

  for (const child of Array.from(el.childNodes)) {
    const clean = sanitizeNode(child, doc);
    if (clean) cleanEl.appendChild(clean);
  }

  return cleanEl;
}

export function renderRichDescription(raw: string): string {
  const trimmed = raw.trim();
  if (!trimmed) return "";

  const html = looksLikeHtml(trimmed) ? trimmed : markdownToHtml(trimmed);
  const parser = new DOMParser();
  const parsed = parser.parseFromString(html, "text/html");
  const outDoc = document.implementation.createHTMLDocument("");
  const container = outDoc.createElement("div");

  for (const child of Array.from(parsed.body.childNodes)) {
    const clean = sanitizeNode(child, outDoc);
    if (clean) container.appendChild(clean);
  }

  return container.innerHTML;
}
