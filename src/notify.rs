//! Windows notification access (UserNotificationListener). No UI code here.
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::Result;
use windows::Foundation::Size;
use windows::UI::Notifications::Management::{UserNotificationListener as Listener, UserNotificationListenerAccessStatus as Access};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Clone)]
pub struct Item {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    pub icon: Option<Arc<Vec<u8>>>,
}

#[derive(Default)]
pub struct Inbox {
    pub items: Vec<Item>,
    pub status: &'static str,
}

pub struct Watcher {
    pub inbox: Arc<Mutex<Inbox>>,
    pub enabled: Arc<AtomicBool>,
    remove: Sender<u32>,
}

impl Watcher {
    pub fn start() -> Watcher {
        let inbox: Arc<Mutex<Inbox>> = Default::default();
        let enabled = Arc::new(AtomicBool::new(false));
        let (remove, removals) = channel::<u32>();
        let (out, on) = (inbox.clone(), enabled.clone());
        std::thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let mut seen: Option<HashSet<u32>> = None;
            let mut asked = false;
            loop {
                let wait = removals.recv_timeout(Duration::from_millis(1500));
                if !on.load(Ordering::Relaxed) {
                    seen = None;
                    continue;
                }
                let status = match Listener::Current() {
                    Err(_) => "Not supported on this PC",
                    Ok(listener) => {
                        if let Ok(id) = wait {
                            let _ = listener.RemoveNotification(id);
                        }
                        if !asked {
                            asked = true;
                            let _ = listener.RequestAccessAsync().and_then(|a| a.get());
                        }
                        match listener.GetAccessStatus() {
                            Ok(Access::Allowed) => match read(&listener, &mut seen) {
                                Ok(new) => {
                                    if let Ok(mut i) = out.lock() {
                                        i.items.extend(new);
                                    }
                                    "Access allowed"
                                }
                                Err(_) => "Windows refused the request",
                            },
                            Ok(_) => "Access not allowed by Windows",
                            Err(_) => "Not supported for this app",
                        }
                    }
                };
                if let Ok(mut i) = out.lock() {
                    i.status = status;
                }
            }
        });
        Watcher { inbox, enabled, remove }
    }

    pub fn remove(&self, id: u32) {
        let _ = self.remove.send(id);
    }
}

/// Notifications that arrived since the previous poll. The first poll only takes note.
fn read(listener: &Listener, seen: &mut Option<HashSet<u32>>) -> Result<Vec<Item>> {
    let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.get()?;
    let mut now = HashSet::new();
    let mut new = Vec::new();
    for n in &list {
        let id = n.Id()?;
        now.insert(id);
        if seen.as_ref().is_some_and(|s| !s.contains(&id)) {
            new.push(item(&n, id));
        }
    }
    *seen = Some(now);
    Ok(new)
}

fn item(n: &UserNotification, id: u32) -> Item {
    let info = n.AppInfo().ok();
    let display = info.as_ref().and_then(|i| i.DisplayInfo().ok());
    let text: Vec<String> = (|| -> Result<Vec<String>> {
        let binding = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
        let mut out = Vec::new();
        for t in &binding.GetTextElements()? {
            out.push(t.Text()?.to_string());
        }
        Ok(out)
    })()
    .unwrap_or_default();
    let icon = display.as_ref().and_then(|d| {
        let stream = d.GetLogo(Size { Width: 64.0, Height: 64.0 }).ok()?.OpenReadAsync().ok()?.get().ok()?;
        crate::media::square(&stream).ok().map(Arc::new)
    });
    Item {
        id,
        app: display.and_then(|d| d.DisplayName().ok()).map_or_else(|| "Unknown app".into(), |s| s.to_string()),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map_or_else(String::new, |s| s.to_string()),
        title: text.first().cloned().unwrap_or_else(|| "New notification".into()),
        body: text.get(1..).map_or_else(String::new, |t| t.join("\n")),
        icon,
    }
}
