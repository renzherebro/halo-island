// Keeps one record per tab and sends it to Halo Island on this computer only.
const ISLAND = 'http://127.0.0.1:47653/tab';
const ART = 160;
const tabs = new Set();
const covers = new Map(); // art address -> base64 pixels

async function browserName() {
  if (navigator.brave) return 'brave';
  const brands = (navigator.userAgentData?.brands || []).map(b => b.brand);
  return brands.includes('Microsoft Edge') ? 'msedge' : 'chrome';
}

// Cover as 160x160 BGRA pixels, so the island needs no image decoder.
async function cover(url) {
  if (covers.has(url)) return covers.get(url);
  const image = await createImageBitmap(await (await fetch(url)).blob());
  const side = Math.min(image.width, image.height);
  const canvas = new OffscreenCanvas(ART, ART);
  const g = canvas.getContext('2d');
  g.fillStyle = '#000';
  g.fillRect(0, 0, ART, ART);
  g.drawImage(image, (image.width - side) / 2, (image.height - side) / 2, side, side, 0, 0, ART, ART);
  const px = g.getImageData(0, 0, ART, ART).data;
  let text = '';
  for (let i = 0; i < px.length; i += 4) text += String.fromCharCode(px[i + 2], px[i + 1], px[i], 255);
  const data = btoa(text);
  if (covers.size > 8) covers.delete(covers.keys().next().value);
  covers.set(url, data);
  return data;
}

async function send(tab, state) {
  const post = async extra => {
    const body = JSON.stringify({ tab: tab.id, browser: await browserName(), host: new URL(tab.url).hostname, ...state, ...extra });
    return (await fetch(ISLAND, { method: 'POST', body })).json();
  };
  try {
    let answer = await post({});
    if (answer.needArt && state.art) answer = await post({ pixels: await cover(state.art) });
    for (const command of answer.commands || []) {
      await chrome.tabs.sendMessage(tab.id, { halo: 'command', command });
    }
  } catch (e) { /* Halo Island is not running, or the cover could not be read */ }
}

chrome.runtime.onMessage.addListener((message, sender) => {
  if (message.halo === 'state' && sender.tab && sender.frameId === 0) {
    tabs.add(sender.tab.id);
  }
});

let busy = false;
setInterval(async () => {
  if (busy) return;
  busy = true;
  for (const id of [...tabs]) {
    try {
      const tab = await chrome.tabs.get(id);
      const state = await chrome.tabs.sendMessage(id, { halo: 'poll' }, { frameId: 0 });
      if (state) await send(tab, state); else tabs.delete(id);
    } catch (e) { tabs.delete(id); }
  }
  busy = false;
}, 500);
