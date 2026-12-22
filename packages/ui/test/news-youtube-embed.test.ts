import assert from "node:assert/strict";
import test from "node:test";
import {
  parseYouTubeVideo,
  splitHtmlWithYouTubeEmbeds,
} from "../src/lib/safe-url.ts";

test("parseYouTubeVideo handles watch, youtu.be, shorts, live, embed, and timestamps", () => {
  const watch = parseYouTubeVideo("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=1m30s");
  assert.ok(watch);
  assert.equal(watch.videoId, "dQw4w9WgXcQ");
  assert.equal(watch.startSeconds, 90);
  assert.equal(
    watch.embedUrl,
    "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ?rel=0&start=90",
  );

  const shortLink = parseYouTubeVideo("https://youtu.be/abcDEF123_-?t=45");
  assert.ok(shortLink);
  assert.equal(shortLink.videoId, "abcDEF123_-");
  assert.equal(shortLink.startSeconds, 45);

  const shorts = parseYouTubeVideo("https://www.youtube.com/shorts/1234567890a");
  assert.ok(shorts);
  assert.equal(shorts.videoId, "1234567890a");

  const live = parseYouTubeVideo("https://www.youtube.com/live/1234567890b");
  assert.ok(live);
  assert.equal(live.videoId, "1234567890b");

  // Reject invalid IDs & non-YouTube domains
  assert.equal(parseYouTubeVideo("https://www.youtube.com/watch?v=short"), null);
  assert.equal(parseYouTubeVideo("https://evil.com/watch?v=dQw4w9WgXcQ"), null);
  assert.equal(parseYouTubeVideo("javascript:alert(1)"), null);
});

test("splitHtmlWithYouTubeEmbeds converts anchor & bare YouTube links and deduplicates onebox duplicates", () => {
  const html = `
    <p>Check out our latest WoW Forever preview:</p>
    <div>
      <a href="https://www.youtube.com/watch?v=dQw4w9WgXcQ"><img src="https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg"></a>
      <a href="https://www.youtube.com/watch?v=dQw4w9WgXcQ">https://www.youtube.com/watch?v=dQw4w9WgXcQ</a>
    </div>
    <p>And watch the second clip here: https://youtu.be/abcDEF123_-?t=12</p>
  `;
  const segs = splitHtmlWithYouTubeEmbeds(html);
  const ytSegs = segs.filter((s) => s.type === "youtube");
  assert.equal(ytSegs.length, 2);
  assert.equal(ytSegs[0].videoId, "dQw4w9WgXcQ");
  assert.equal(ytSegs[1].videoId, "abcDEF123_-");
  assert.equal(ytSegs[1].startSeconds, 12);
});
