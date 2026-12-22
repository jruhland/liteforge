import crypto from "node:crypto";
import { createMiddleware, createStart } from "@tanstack/react-start";

const cspNonceMiddleware = createMiddleware().server(
  async ({ next, request }) => {
    const upstreamNonce = request.headers.get("x-liteforge-csp-nonce")?.trim();
    const cspNonce =
      upstreamNonce && /^[a-zA-Z0-9+/=_-]{16,64}$/.test(upstreamNonce)
        ? upstreamNonce
        : crypto.randomBytes(16).toString("hex");

    const result = await next({
      context: {
        cspNonce,
      },
    });
    result.response.headers.set("x-liteforge-csp-nonce", cspNonce);
    return result;
  },
);

export const startInstance = createStart(() => ({
  requestMiddleware: [cspNonceMiddleware],
}));
