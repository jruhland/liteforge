import { useMemo } from "react";
import {
  sanitizeClientHtml,
  splitHtmlWithYouTubeEmbeds,
} from "../lib/safe-url";

export interface NewsArticleBodyProps {
  html: string;
  className?: string;
}

/**
 * Renders sanitized Blizzard Blue Post / News HTML with inline playable
 * privacy-enhanced YouTube embeds (`youtube-nocookie.com`) wherever YouTube
 * video URLs appear in the post.
 */
export function NewsArticleBody({ html, className }: NewsArticleBodyProps) {
  const segments = useMemo(() => {
    const clean = sanitizeClientHtml(html);
    return splitHtmlWithYouTubeEmbeds(clean);
  }, [html]);

  return (
    <div className={className ? `lf-blue-prose ${className}` : "lf-blue-prose"}>
      {segments.map((seg, idx) => {
        if (seg.type === "html") {
          return (
            <div
              key={`html-${idx}`}
              className="lf-blue-prose-chunk"
              dangerouslySetInnerHTML={{ __html: seg.html }}
            />
          );
        }
        const label = seg.title || "YouTube Video";
        return (
          <figure
            key={`yt-${seg.videoId}-${idx}`}
            className="lf-news-video-embed"
          >
            <div className="lf-news-video-frame">
              <iframe
                src={seg.embedUrl}
                title={label}
                loading="lazy"
                allow="accelerometer; autoplay; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share"
                referrerPolicy="strict-origin-when-cross-origin"
                allowFullScreen
              />
            </div>
            {seg.title ? (
              <figcaption className="lf-news-video-caption">
                <span>{seg.title}</span>
              </figcaption>
            ) : null}
          </figure>
        );
      })}
    </div>
  );
}
