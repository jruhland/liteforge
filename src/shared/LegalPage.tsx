import { Link } from "@tanstack/react-router";

export interface LegalSection {
  id: string;
  title: string;
  paragraphs: string[];
  bullets?: string[];
}

export function LegalPage({
  kicker,
  title,
  subtitle,
  lastUpdated,
  sections,
  activeDoc,
  attribution,
}: {
  kicker: string;
  title: string;
  subtitle: string;
  lastUpdated: string;
  sections: LegalSection[];
  activeDoc: "terms" | "privacy";
  attribution: string;
}) {
  return (
    <div
      className="lf-atlas-shell"
      style={{ maxWidth: 1020, margin: "0 auto", paddingTop: 28, paddingBottom: 48 }}
    >
      <div
        className="lf-section-card"
        style={{
          padding: "28px 30px",
          marginBottom: 18,
          background:
            "linear-gradient(135deg, rgba(212, 168, 83, 0.08) 0%, rgba(14, 16, 23, 0.96) 60%)",
          borderColor: "rgba(212, 168, 83, 0.28)",
        }}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "flex-start",
            gap: 16,
            flexWrap: "wrap",
          }}
        >
          <div>
            <span className="lf-guides-kicker">{kicker}</span>
            <h1 style={{ margin: "6px 0 8px", fontSize: "clamp(1.6rem, 3vw, 2.15rem)" }}>
              {title}
            </h1>
            <p className="meta" style={{ margin: 0, maxWidth: 640, fontSize: "0.95rem", lineHeight: 1.55 }}>
              {subtitle}
            </p>
          </div>
          <div style={{ display: "flex", flexDirection: "column", alignItems: "flex-end", gap: 8 }}>
            <span
              className="lf-codex-chip forever"
              style={{ fontSize: 11.5, letterSpacing: "0.02em" }}
            >
              Updated {lastUpdated}
            </span>
            <div style={{ display: "flex", gap: 8 }}>
              <Link
                to="/terms"
                preload="intent"
                className={`lf-mini-btn ${activeDoc === "terms" ? "active" : ""}`}
                style={{ textDecoration: "none" }}
              >
                Terms of Service
              </Link>
              <Link
                to="/privacy"
                preload="intent"
                className={`lf-mini-btn ${activeDoc === "privacy" ? "active" : ""}`}
                style={{ textDecoration: "none" }}
              >
                Privacy Policy
              </Link>
            </div>
          </div>
        </div>
      </div>

      <div
        style={{
          display: "grid",
          gridTemplateColumns: "minmax(0, 220px) minmax(0, 1fr)",
          gap: 18,
          alignItems: "start",
        }}
      >
        <nav
          aria-label="Table of contents"
          className="lf-section-card"
          style={{
            position: "sticky",
            top: 84,
            padding: "16px 14px",
            display: "flex",
            flexDirection: "column",
            gap: 4,
          }}
        >
          <div
            className="lf-footer-heading"
            style={{ marginBottom: 6, paddingLeft: 8 }}
          >
            Contents
          </div>
          {sections.map((sec, idx) => (
            <a
              key={sec.id}
              href={`#${sec.id}`}
              style={{
                display: "block",
                padding: "6px 8px",
                borderRadius: 6,
                fontSize: 12.5,
                lineHeight: 1.35,
                color: "var(--text-secondary)",
                textDecoration: "none",
              }}
            >
              <span style={{ color: "#d4a853", marginRight: 6, fontVariantNumeric: "tabular-nums" }}>
                {idx + 1}.
              </span>
              {sec.title}
            </a>
          ))}
        </nav>

        <article
          className="lf-section-card"
          style={{
            padding: "24px 28px",
            display: "flex",
            flexDirection: "column",
            gap: 24,
          }}
        >
          {sections.map((sec, idx) => (
            <section
              key={sec.id}
              id={sec.id}
              style={{ scrollMarginTop: 96 }}
            >
              <h2
                style={{
                  margin: "0 0 10px",
                  fontSize: "1.12rem",
                  color: "#f8fafc",
                  display: "flex",
                  alignItems: "baseline",
                  gap: 8,
                }}
              >
                <span style={{ color: "#d4a853", fontSize: "0.95rem", fontVariantNumeric: "tabular-nums" }}>
                  {idx + 1}.
                </span>
                <span>{sec.title}</span>
              </h2>
              {sec.paragraphs.map((p, i) => (
                <p
                  key={i}
                  style={{
                    margin: i === sec.paragraphs.length - 1 && !sec.bullets ? 0 : "0 0 10px",
                    color: "var(--text-secondary)",
                    fontSize: "0.93rem",
                    lineHeight: 1.65,
                  }}
                >
                  {p}
                </p>
              ))}
              {sec.bullets && sec.bullets.length > 0 && (
                <ul
                  style={{
                    margin: "8px 0 0",
                    paddingLeft: 20,
                    display: "flex",
                    flexDirection: "column",
                    gap: 6,
                    color: "var(--text-secondary)",
                    fontSize: "0.92rem",
                    lineHeight: 1.6,
                  }}
                >
                  {sec.bullets.map((b, i) => (
                    <li key={i}>{b}</li>
                  ))}
                </ul>
              )}
            </section>
          ))}

          <div
            style={{
              marginTop: 8,
              paddingTop: 16,
              borderTop: "1px solid var(--border)",
              fontSize: 12,
              color: "var(--text-muted, #9ca3af)",
              lineHeight: 1.55,
            }}
          >
            {attribution}{" "}
            <a
              href="https://github.com/jruhland/liteforge"
              target="_blank"
              rel="noopener noreferrer"
              className="lf-text-link"
            >
              View source &amp; open an issue on GitHub →
            </a>
          </div>
        </article>
      </div>
    </div>
  );
}
