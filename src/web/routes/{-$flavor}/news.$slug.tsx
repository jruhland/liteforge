import { createFileRoute, Link, notFound } from "@tanstack/react-router";
import { ExternalLinkIcon } from "../../../icons";
import { sharedClient } from "../../../shared/client";
import {
  flavorToSlug,
  getFlavorInfo,
  resolveRouteFlavor,
} from "../../../shared/flavors";
import { safeExternalHref, sanitizeClientHtml } from "../../../shared/safeUrl";

export const Route = createFileRoute("/{-$flavor}/news/$slug")({
  loader: async ({ params }) => {
    if (!resolveRouteFlavor(params.flavor)) {
      throw notFound();
    }
    try {
      return await sharedClient.getNewsPost(params.slug);
    } catch {
      throw notFound();
    }
  },
  head: ({ loaderData }) => {
    const p = loaderData?.post;
    if (!p) {
      return { meta: [{ title: "Blue Post — LiteForge News" }] };
    }
    const fl = getFlavorInfo(p.flavor);
    const title = `${p.title} — ${fl.label} ${p.badge} — LiteForge`;
    const desc = p.excerpt.slice(0, 220);
    return {
      meta: [
        { title },
        { name: "description", content: desc },
        { property: "og:title", content: title },
        { property: "og:description", content: desc },
        { property: "og:type", content: "article" },
      ],
    };
  },
  component: NewsArticleRouteComponent,
});

function NewsArticleRouteComponent() {
  const { post, bodyHtml, related } = Route.useLoaderData();
  const fl = getFlavorInfo(post.flavor);
  const flSlug = flavorToSlug(post.flavor);
  const pubDate = new Date(post.publishedAt * 1000).toLocaleString("en-US", {
    month: "long",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });

  return (
    <div className="lf-news-page">
      <div className="lf-news-layout" style={{ paddingTop: "24px" }}>
        <article className="lf-news-main">
          <nav className="lf-breadcrumb" aria-label="Breadcrumb">
            <Link to="/{-$flavor}" params={{ flavor: flSlug }} preload="intent">
              {fl.label}
            </Link>
            <span>/</span>
            <Link to="/{-$flavor}" params={{ flavor: flSlug }} preload="intent">
              Blue Tracker
            </Link>
            <span>/</span>
            <span>{post.badge}</span>
          </nav>

          <div className="lf-blue-article-card">
            <div className="lf-blue-meta-top">
              <span className="lf-blue-badge">{post.badge}</span>
              <span className="lf-blue-cat">{post.categoryLabel}</span>
              <span className="lf-blue-time">{pubDate}</span>
            </div>

            <h1 className="lf-blue-article-title">{post.title}</h1>

            <div className="lf-blue-article-author-bar">
              <div className="lf-blue-author">
                {post.authorAvatar ? (
                  <img
                    src={post.authorAvatar}
                    alt={post.authorName}
                    className="lf-blue-avatar"
                  />
                ) : (
                  <span className="lf-blue-avatar-fallback">B</span>
                )}
                <div>
                  <div className="lf-blue-author-name">{post.authorName}</div>
                  <div className="lf-blue-author-role">{post.authorRole}</div>
                </div>
              </div>

              {safeExternalHref(post.sourceUrl) && (
                <a
                  href={safeExternalHref(post.sourceUrl)}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="lf-blue-read-btn"
                  title="View original post on Blizzard Forums"
                >
                  <span>View Original</span>
                  <ExternalLinkIcon />
                </a>
              )}
            </div>

            <div
              className="lf-blue-prose"
              dangerouslySetInnerHTML={{ __html: sanitizeClientHtml(bodyHtml) }}
            />
          </div>
        </article>

        <aside className="lf-news-rail">
          <div className="lf-rail-module">
            <div className="lf-rail-header">
              <span className="lf-rail-kicker">
                {fl.shortLabel} Codex Cross-Reference
              </span>
            </div>
            <p className="meta" style={{ margin: 0, lineHeight: 1.55 }}>
              Look up items, quests, spells, NPC drop tables, and spawn
              coordinates for {fl.label} ({fl.patchTag}).
            </p>
            <Link
              to="/{-$flavor}/codex"
              params={{ flavor: flSlug }}
              preload="intent"
              className="lf-blue-read-btn"
              style={{ justifyContent: "center" }}
            >
              Open {fl.shortLabel} Codex →
            </Link>
          </div>

          {related.length > 0 && (
            <div className="lf-rail-module">
              <div className="lf-rail-header">
                <span className="lf-rail-kicker">
                  More {fl.shortLabel} Dispatches
                </span>
                <Link
                  to="/{-$flavor}"
                  params={{ flavor: flSlug }}
                  preload="intent"
                  className="lf-rail-link"
                >
                  All →
                </Link>
              </div>
              <div className="lf-rail-list">
                {related.map((r) => (
                  <Link
                    key={r.postId}
                    to="/{-$flavor}/news/$slug"
                    params={{
                      flavor: flavorToSlug(r.flavor),
                      slug: r.slug,
                    }}
                    preload="intent"
                    className="lf-rail-row"
                  >
                    <div>
                      <div className="lf-rail-row-title">{r.title}</div>
                      <div className="lf-rail-row-meta">
                        {r.badge} · {r.authorName}
                      </div>
                    </div>
                  </Link>
                ))}
              </div>
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}
