import { render } from "preact";
import { App } from "./App";
import "./styles.css";

export function mountLiteForge(root: HTMLElement) {
  render(<App />, root);
}

declare global {
  interface Window {
    __LITEFORGE_MOUNT__?: (root: HTMLElement) => void;
  }
}

window.__LITEFORGE_MOUNT__ = mountLiteForge;
