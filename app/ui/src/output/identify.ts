declare global {
  interface Window {
    /** Set by Rust before the page loads. */
    __SCREEN_NUMBER__?: number;
  }
}

document.body.textContent = String(window.__SCREEN_NUMBER__ ?? "");

export {};
