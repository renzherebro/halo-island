// Passes messages between the page and the extension.
(() => {
  let latest = null;
  window.addEventListener('halo-state', e => { latest = JSON.parse(e.detail); });
  const state = () => {
    window.dispatchEvent(new CustomEvent('halo-ask'));
    return latest;
  };
  const announce = () => {
    const s = state();
    if (s) { chrome.runtime.sendMessage({ halo: 'state', state: s }).catch(() => {}); }
  };

  chrome.runtime.onMessage.addListener((message, sender, reply) => {
    if (message.halo === 'poll') reply(state());
    if (message.halo === 'command') {
      window.dispatchEvent(new CustomEvent('halo-command', { detail: JSON.stringify(message.command) }));
    }
  });
  // These wake the extension. After that it does the polling, because
  // timers in background tabs are slowed down by the browser.
  for (const type of ['play', 'pause', 'loadedmetadata', 'seeked']) {
    document.addEventListener(type, () => setTimeout(announce, 100), true);
  }
  setInterval(announce, 2000);
})();
