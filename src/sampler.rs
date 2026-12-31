//! Volume, audio level and PC statistics, all read away from the UI thread.
use crate::system::{Probes, Stats};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

#[derive(Default, Clone)]
pub struct Live {
    pub stats: Stats,
    /// (level 0..1, muted)
    pub volume: Option<(f32, bool)>,
    /// Loudness of what is playing right now, 0..1.
    pub peak: f32,
}

pub enum Command {
    Volume(f32),
    Mute(bool),
    Fast(bool),
}

pub struct Sampler {
    shared: Arc<Mutex<Live>>,
    tx: Sender<Command>,
}

impl Sampler {
    pub fn start() -> Sampler {
        let shared = Arc::new(Mutex::new(Live::default()));
        let (tx, rx) = channel();
        let out = shared.clone();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let mut live = Live::default();
            let mut probes = Probes::default();
            let mut sampled: Option<Instant> = None;
            let mut fast = false;
            loop {
                // The level meter needs quick reads only while bars are on screen.
                match rx.recv_timeout(Duration::from_millis(if fast { 40 } else { 150 })) {
                    Ok(c) => {
                        for c in std::iter::once(c).chain(rx.try_iter()) {
                            match c {
                                Command::Volume(v) => crate::audio::set_level(v),
                                Command::Mute(m) => crate::audio::set_mute(m),
                                Command::Fast(f) => fast = f,
                            }
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                live.volume = crate::audio::read();
                live.peak = if fast { crate::audio::peak() } else { 0.0 };
                if let Ok(mut s) = out.lock() {
                    s.volume = live.volume;
                    s.peak = live.peak;
                }
                if sampled.map_or(true, |t| t.elapsed() >= Duration::from_secs(1)) {
                    sampled = Some(Instant::now());
                    live.stats.sample(&mut probes);
                    if let Ok(mut s) = out.lock() {
                        s.stats = live.stats.clone();
                    }
                }
            }
        });
        Sampler { shared, tx }
    }
    pub fn live(&self) -> Live {
        self.shared.lock().map(|l| l.clone()).unwrap_or_default()
    }
    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
}
