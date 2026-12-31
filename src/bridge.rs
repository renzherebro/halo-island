//! Receives per-tab media details from the Halo Island Bridge browser extension.
//! Listens on this computer only. Web pages cannot use it: every request must
//! come from an extension, and a page cannot fake that Origin header.
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PORT: u16 = 47653;
const ART_BYTES: usize = 160 * 160 * 4;
/// A tab that stops reporting (closed, or the browser quit) is dropped after this.
const STALE: Duration = Duration::from_secs(4);

/// Everything here comes from one tab at one moment, so it is never mixed.
#[derive(Clone)]
pub struct Tab {
    pub id: i64,
    pub browser: String,
    pub host: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub can_seek: bool,
    pub duration: f64,
    pub position: f64,
    pub rate: f64,
    pub at: Instant,
    art_url: String,
    pub art: Option<Arc<Vec<u8>>>,
}

#[derive(Default)]
struct State {
    tabs: HashMap<(String, i64), Tab>,
    commands: HashMap<(String, i64), Vec<Value>>,
}

#[derive(Clone, Default)]
pub struct Bridge(Arc<Mutex<State>>);

impl Bridge {
    pub fn start() -> Bridge {
        let bridge = Bridge::default();
        let out = bridge.clone();
        std::thread::spawn(move || {
            // If the port is taken the island still works from Windows' media details.
            let Ok(listener) = TcpListener::bind(("127.0.0.1", PORT)) else { return };
            for stream in listener.incoming().flatten() {
                let _ = out.serve(stream);
            }
        });
        bridge
    }

    pub fn tabs(&self) -> Vec<Tab> {
        let Ok(mut s) = self.0.lock() else { return Vec::new() };
        s.tabs.retain(|_, t| t.at.elapsed() < STALE);
        let mut list: Vec<Tab> = s.tabs.values().cloned().collect();
        list.sort_by(|a, b| (&a.browser, a.id).cmp(&(&b.browser, b.id)));
        list
    }

    /// Queues a button press for one tab; it is handed over with its next report.
    pub fn command(&self, browser: &str, tab: i64, action: &str, value: f64) {
        if let Ok(mut s) = self.0.lock() {
            s.commands
                .entry((browser.to_string(), tab))
                .or_default()
                .push(json!({ "action": action, "value": value }));
        }
    }

    fn serve(&self, mut stream: TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_millis(500)))?;
        stream.set_write_timeout(Some(Duration::from_millis(500)))?;
        let mut data = Vec::new();
        let mut chunk = [0u8; 8192];
        let (head_end, length) = loop {
            let n = stream.read(&mut chunk)?;
            if n == 0 || data.len() > 300_000 {
                return Ok(());
            }
            data.extend_from_slice(&chunk[..n]);
            let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
            let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
            let header = |name: &str| {
                head.lines().find_map(|l| l.strip_prefix(name)).map(|v| v.trim().to_string())
            };
            let allowed = head.starts_with("post /tab ")
                && header("origin:").is_some_and(|o| o.starts_with("chrome-extension://"));
            let length: usize = header("content-length:").and_then(|v| v.parse().ok()).unwrap_or(0);
            if !allowed || length > 250_000 {
                return stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            }
            break (end + 4, length);
        };
        while data.len() < head_end + length {
            let n = stream.read(&mut chunk)?;
            if n == 0 {
                return Ok(());
            }
            data.extend_from_slice(&chunk[..n]);
        }
        let reply = serde_json::from_slice::<Value>(&data[head_end..head_end + length])
            .ok()
            .and_then(|v| self.report(&v))
            .unwrap_or_else(|| json!({}))
            .to_string();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
            reply.len()
        )
    }

    fn report(&self, v: &Value) -> Option<Value> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").chars().take(300).collect::<String>();
        let number = |k: &str| v.get(k).and_then(Value::as_f64).filter(|n| n.is_finite()).unwrap_or(0.0).max(0.0);
        let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
        let id = v.get("tab")?.as_i64()?;
        let browser = text("browser");
        let art_url = v.get("art").and_then(Value::as_str).unwrap_or("").to_string();
        let key = (browser.clone(), id);
        let mut s = self.0.lock().ok()?;
        // Keep a cover only while it still belongs to the same picture address.
        let mut art = s.tabs.get(&key).filter(|t| t.art_url == art_url).and_then(|t| t.art.clone());
        if let Some(pixels) = v.get("pixels").and_then(Value::as_str) {
            art = base64(pixels).filter(|p| p.len() == ART_BYTES).map(Arc::new);
        }
        let need_art = art.is_none() && !art_url.is_empty() && v.get("pixels").is_none();
        s.tabs.insert(key.clone(), Tab {
            id,
            browser,
            host: text("host"),
            title: text("title"),
            artist: text("artist"),
            album: text("album"),
            playing: flag("playing"),
            can_seek: flag("canSeek"),
            duration: number("duration"),
            position: number("position"),
            rate: number("rate"),
            at: Instant::now(),
            art_url,
            art,
        });
        let commands = s.commands.remove(&key).unwrap_or_default();
        Some(json!({ "needArt": need_art, "commands": commands }))
    }
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u32, 0);
    for c in text.bytes().take_while(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}
