// Runs inside the page, where the site's media details and players can be seen.
(() => {
  const players = new Set();
  const handlers = {};

  // Some sites (Spotify) use players that are never added to the page.
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function (...args) {
    players.add(this);
    return play.apply(this, args);
  };
  // Keep the site's own next / previous / play buttons so Halo Island can press them.
  if (navigator.mediaSession) {
    const set = navigator.mediaSession.setActionHandler.bind(navigator.mediaSession);
    navigator.mediaSession.setActionHandler = (name, fn) => {
      handlers[name] = fn;
      return set(name, fn);
    };
  }

  function player() {
    document.querySelectorAll('video,audio').forEach(p => players.add(p));
    const list = [...players].filter(p => p.currentSrc && p.readyState > 0);
    return list.find(p => !p.paused && !p.ended && !p.muted && p.volume > 0)
      || list.find(p => !p.paused && !p.ended)
      || list.find(p => p.currentTime > 0);
  }

  // Only tabs that publish a title through the Media Session API are reported.
  function state() {
    const meta = navigator.mediaSession && navigator.mediaSession.metadata;
    const p = player();
    if (!meta || !meta.title || !p) return null;
    const art = [...(meta.artwork || [])].pop();
    return {
      title: meta.title, artist: meta.artist || '', album: meta.album || '',
      art: art ? new URL(art.src, location.href).href : '',
      playing: !p.paused && !p.ended && !p.muted && p.volume > 0,
      duration: Number.isFinite(p.duration) ? p.duration : 0,
      position: p.currentTime || 0,
      rate: p.playbackRate || 1,
      canSeek: Number.isFinite(p.duration) && p.duration > 0
    };
  }

  function run(command) {
    const p = player();
    const press = (name, extra) => handlers[name] && handlers[name]({ action: name, ...extra });
    if (command.action === 'next') press('nexttrack');
    else if (command.action === 'previous') press('previoustrack');
    else if (command.action === 'seek' && p) {
      if (handlers.seekto) press('seekto', { seekTime: command.value });
      else p.currentTime = command.value;
    } else if (command.action === 'toggle' && p) {
      const name = p.paused ? 'play' : 'pause';
      if (handlers[name]) press(name); else if (p.paused) p.play(); else p.pause();
    }
  }

  window.addEventListener('halo-ask', () => {
    window.dispatchEvent(new CustomEvent('halo-state', { detail: JSON.stringify(state()) }));
  });
  window.addEventListener('halo-command', e => run(JSON.parse(e.detail)));
})();
