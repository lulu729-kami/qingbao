(() => {
  if (window.__TAURI_INTERNALS__?.metadata?.currentWebview?.label === "main") {
    Object.freeze(Object.prototype);
  }
})();
