import { createServer } from "node:http";
import { Readable } from "node:stream";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

const host = process.env.LITEFORGE_SSR_HOST || "127.0.0.1";
const port = Number(process.env.LITEFORGE_SSR_PORT || "3001");
const distDir = process.env.LITEFORGE_WEB_DIST || resolve(process.cwd(), "dist-web");
const serverEntryPath = resolve(distDir, "server", "server.js");

const mod = await import(pathToFileURL(serverEntryPath).href);
const serverEntry = mod.default;

if (!serverEntry || typeof serverEntry.fetch !== "function") {
  throw new Error(`Invalid TanStack Start server entry at ${serverEntryPath}`);
}

const server = createServer(async (req, res) => {
  try {
    const proto = req.headers["x-forwarded-proto"] || "http";
    const authority = req.headers.host || `${host}:${port}`;
    const url = `${proto}://${authority}${req.url || "/"}`;

    const headers = new Headers();
    for (const [k, v] of Object.entries(req.headers)) {
      if (v === undefined) continue;
      if (Array.isArray(v)) {
        for (const item of v) headers.append(k, item);
      } else {
        headers.set(k, v);
      }
    }

    const method = req.method || "GET";
    const hasBody = method !== "GET" && method !== "HEAD";
    const webReq = new Request(url, {
      method,
      headers,
      body: hasBody ? Readable.toWeb(req) : undefined,
      // @ts-expect-error Node fetch duplex option for streaming request bodies
      duplex: hasBody ? "half" : undefined,
    });

    const webRes = await serverEntry.fetch(webReq);

    res.statusCode = webRes.status;
    webRes.headers.forEach((value, key) => {
      const lower = key.toLowerCase();
      if (lower === "content-encoding" || lower === "content-length" || lower === "transfer-encoding") {
        return;
      }
      res.setHeader(key, value);
    });
    const setCookies =
      typeof webRes.headers.getSetCookie === "function"
        ? webRes.headers.getSetCookie()
        : [];
    if (setCookies.length > 0) {
      res.setHeader("set-cookie", setCookies);
    }

    if (!webRes.body || method === "HEAD") {
      res.end();
      return;
    }

    const nodeStream = Readable.fromWeb(webRes.body);
    nodeStream.on("error", (err) => {
      console.error("[LiteForge SSR stream error]", err);
      if (!res.headersSent) res.statusCode = 500;
      res.end();
    });
    nodeStream.pipe(res);
  } catch (err) {
    console.error("[LiteForge SSR request error]", err);
    if (!res.headersSent) {
      res.statusCode = 500;
      res.setHeader("content-type", "text/plain; charset=utf-8");
    }
    res.end("Internal SSR Error");
  }
});

server.listen(port, host, () => {
  console.log(`LiteForge TanStack Start SSR worker listening on http://${host}:${port}`);
});
