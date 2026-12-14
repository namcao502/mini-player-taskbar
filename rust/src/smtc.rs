//! SMTC on its own MTA thread. Every WinRT call (including the blocking `join`s) happens
//! here; WinRT events only queue a request, and the UI learns of changes by a posted message.

use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as WinStatus,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::logic::session::pick_best;
use crate::logic::timeline::{PlaybackStatus, Timeline, has_ended};

/// Posted to the band whenever the shared snapshot changed.
pub const WM_APP_SNAPSHOT: u32 = 0x8000 + 2;
const INIT_RETRIES: u32 = 6;
const INIT_RETRY_DELAY: Duration = Duration::from_secs(3);
const SETTLE_INTERVAL: Duration = Duration::from_millis(300);
const SETTLE_TRIES: u8 = 8;
/// 100ns ticks between 1601-01-01 (WinRT DateTime epoch) and 1970-01-01.
const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;
const TICKS_PER_MS: i64 = 10_000;

pub enum SmtcRequest {
    Resync,
    RefreshMedia,
    ReadTimeline,
    Transport(Transport),
    Seek(i64),
    Shutdown,
}

pub enum Transport {
    Previous,
    PlayPause,
    Next,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaText {
    Track { title: String, artist: String },
    /// Metadata is still loading: leave the shown track alone.
    Keep,
    NoMedia,
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaSnapshot {
    pub media: MediaText,
    pub is_playing: bool,
    pub timeline: Timeline,
    pub can_previous: bool,
    pub can_next: bool,
    pub has_session: bool,
}

impl MediaSnapshot {
    pub fn initial() -> MediaSnapshot {
        MediaSnapshot {
            media: MediaText::Keep,
            is_playing: false,
            timeline: Timeline { start: 0, end: 0, position: 0, updated_unix_ms: None },
            can_previous: false,
            can_next: false,
            has_session: false,
        }
    }
}

pub struct SmtcWorker {
    sender: Sender<SmtcRequest>,
    thread: Option<JoinHandle<()>>,
}

impl SmtcWorker {
    pub fn send(&self, request: SmtcRequest) {
        let _ = self.sender.send(request);
    }

    /// Joins the worker; it only ever posts to the UI thread, so this cannot deadlock.
    pub fn stop(&mut self) {
        let _ = self.sender.send(SmtcRequest::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for SmtcWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn start(hwnd: HWND, shared: Arc<Mutex<MediaSnapshot>>) -> SmtcWorker {
    let (sender, receiver) = mpsc::channel();
    // HWND is not Send; carry the raw value across.
    let hwnd_raw = hwnd.0 as isize;
    let worker_sender = sender.clone();
    let thread = thread::Builder::new()
        .name("smtc".to_string())
        .spawn(move || run(hwnd_raw, shared, worker_sender, receiver))
        .ok();
    SmtcWorker { sender, thread }
}

/// WinRT `DateTime` (100ns since 1601) to unix ms; 0 means the app never set it.
pub fn filetime_to_unix_ms(universal_time: i64) -> Option<i64> {
    if universal_time <= 0 {
        return None;
    }
    Some((universal_time - UNIX_EPOCH_TICKS) / TICKS_PER_MS)
}

fn run(hwnd_raw: isize, shared: Arc<Mutex<MediaSnapshot>>, sender: Sender<SmtcRequest>, receiver: Receiver<SmtcRequest>) {
    let initialized = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    // Scoped so every WinRT object is released before CoUninitialize.
    {
        let mut worker = Worker::new(hwnd_raw, shared, sender);
        worker.run(&receiver);
    }
    if initialized {
        unsafe { CoUninitialize() };
    }
}

struct Worker {
    hwnd_raw: isize,
    shared: Arc<Mutex<MediaSnapshot>>,
    sender: Sender<SmtcRequest>,
    manager: Option<Manager>,
    current_token: Option<i64>,
    sessions_token: Option<i64>,
    /// Every session with its PlaybackInfoChanged token: any of them starting to play triggers a re-pick.
    watched: Vec<(Session, i64)>,
    session: Option<Session>,
    media_token: Option<i64>,
    timeline_token: Option<i64>,
    state: MediaSnapshot,
    published: MediaSnapshot,
    settle_left: u8,
    settle_due: Instant,
}

impl Worker {
    fn new(hwnd_raw: isize, shared: Arc<Mutex<MediaSnapshot>>, sender: Sender<SmtcRequest>) -> Worker {
        Worker {
            hwnd_raw,
            shared,
            sender,
            manager: None,
            current_token: None,
            sessions_token: None,
            watched: Vec::new(),
            session: None,
            media_token: None,
            timeline_token: None,
            state: MediaSnapshot::initial(),
            published: MediaSnapshot::initial(),
            settle_left: 0,
            settle_due: Instant::now(),
        }
    }

    fn run(&mut self, receiver: &Receiver<SmtcRequest>) {
        if !self.init(receiver) {
            return;
        }
        while let Some(request) = self.next_request(receiver) {
            match request {
                SmtcRequest::Shutdown => break,
                SmtcRequest::Resync => self.resync(),
                SmtcRequest::RefreshMedia => self.refresh_media(),
                SmtcRequest::ReadTimeline => self.read_timeline(),
                SmtcRequest::Transport(transport) => self.transport(transport),
                SmtcRequest::Seek(ticks) => self.seek(ticks),
            }
            self.publish();
        }
        self.unhook_all();
    }

    /// SMTC may not be up yet while Explorer starts, hence the retries. False = shut down.
    fn init(&mut self, receiver: &Receiver<SmtcRequest>) -> bool {
        for attempt in 0..=INIT_RETRIES {
            if let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) {
                self.hook_manager(&manager);
                self.manager = Some(manager);
                self.resync();
                self.publish();
                return true;
            }
            if attempt < INIT_RETRIES && !wait_unless_shutdown(receiver, Instant::now() + INIT_RETRY_DELAY) {
                return false;
            }
        }
        self.state.media = MediaText::Unavailable;
        self.publish();
        // Nothing to drive without a manager; just wait for Shutdown.
        while let Ok(request) = receiver.recv() {
            if matches!(request, SmtcRequest::Shutdown) {
                break;
            }
        }
        false
    }

    /// The next request; settle re-reads run in between, on their own 300ms cadence.
    fn next_request(&mut self, receiver: &Receiver<SmtcRequest>) -> Option<SmtcRequest> {
        loop {
            if self.settle_left == 0 {
                return receiver.recv().ok();
            }
            let now = Instant::now();
            if now >= self.settle_due {
                self.settle_tick();
                self.publish();
                continue;
            }
            match receiver.recv_timeout(self.settle_due - now) {
                Ok(request) => return Some(request),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }

    fn hook_manager(&mut self, manager: &Manager) {
        let tx = self.sender.clone();
        self.current_token = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| request(&tx, SmtcRequest::Resync))).ok();
        let tx = self.sender.clone();
        self.sessions_token = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| request(&tx, SmtcRequest::Resync))).ok();
    }

    /// Follows the *playing* session: an ended browser video stays "current" forever otherwise.
    fn resync(&mut self) {
        let Some(manager) = self.manager.clone() else { return };
        let sessions = list_sessions(&manager);
        self.rewatch(&sessions);
        let current = manager.GetCurrentSession().ok();
        let target = pick_best(current.as_ref(), &sessions, |s| status_of(s) == Some(PlaybackStatus::Playing));
        if target != self.session {
            self.unhook_session();
            self.session = target;
            self.hook_session();
            // The first timeline after a switch is often stale at ~0.
            self.settle_left = if self.session.is_some() { SETTLE_TRIES } else { 0 };
            self.settle_due = Instant::now() + SETTLE_INTERVAL;
        }
        self.read_playback();
        self.refresh_media();
    }

    fn rewatch(&mut self, sessions: &[Session]) {
        for (session, token) in self.watched.drain(..) {
            let _ = session.RemovePlaybackInfoChanged(token);
        }
        for session in sessions {
            let tx = self.sender.clone();
            if let Ok(token) = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| request(&tx, SmtcRequest::Resync))) {
                self.watched.push((session.clone(), token));
            }
        }
    }

    fn hook_session(&mut self) {
        let Some(session) = &self.session else { return };
        let tx = self.sender.clone();
        self.media_token = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| request(&tx, SmtcRequest::RefreshMedia))).ok();
        let tx = self.sender.clone();
        self.timeline_token = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| request(&tx, SmtcRequest::ReadTimeline))).ok();
    }

    fn unhook_session(&mut self) {
        let Some(session) = &self.session else { return };
        if let Some(token) = self.media_token.take() {
            let _ = session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.timeline_token.take() {
            let _ = session.RemoveTimelinePropertiesChanged(token);
        }
    }

    fn unhook_all(&mut self) {
        self.unhook_session();
        self.session = None;
        self.rewatch(&[]);
        if let Some(manager) = self.manager.take() {
            if let Some(token) = self.current_token.take() {
                let _ = manager.RemoveCurrentSessionChanged(token);
            }
            if let Some(token) = self.sessions_token.take() {
                let _ = manager.RemoveSessionsChanged(token);
            }
        }
    }

    fn settle_tick(&mut self) {
        self.read_playback();
        self.settle_left = self.settle_left.saturating_sub(1);
        let timeline = &self.state.timeline;
        // Stop early once a real mid-track position with a known duration shows up.
        if timeline.end > timeline.start && timeline.position > timeline.start {
            self.settle_left = 0;
        }
        self.settle_due = Instant::now() + SETTLE_INTERVAL;
    }

    fn read_playback(&mut self) {
        let info = self.session.as_ref().and_then(|s| s.GetPlaybackInfo().ok());
        let status = info.as_ref().and_then(|i| i.PlaybackStatus().ok());
        let controls = info.as_ref().and_then(|i| i.Controls().ok());
        self.state.has_session = self.session.is_some();
        self.state.is_playing = status == Some(WinStatus::Playing);
        self.state.can_previous = controls.as_ref().and_then(|c| c.IsPreviousEnabled().ok()).unwrap_or(false);
        self.state.can_next = controls.as_ref().and_then(|c| c.IsNextEnabled().ok()).unwrap_or(false);
        self.read_timeline();
    }

    fn read_timeline(&mut self) {
        self.state.timeline = self.session.as_ref().and_then(read_timeline_of).unwrap_or(Timeline { start: 0, end: 0, position: 0, updated_unix_ms: None });
    }

    /// Empty title on a live session = metadata still loading, so `Keep` leaves `media` as is.
    fn refresh_media(&mut self) {
        let media = match &self.session {
            None => MediaText::NoMedia,
            Some(session) if is_finished(session) => MediaText::NoMedia,
            Some(session) => read_track(session),
        };
        if media != MediaText::Keep {
            self.state.media = media;
        }
    }

    fn transport(&self, transport: Transport) {
        let Some(session) = &self.session else { return };
        let operation = match transport {
            Transport::Previous => session.TrySkipPreviousAsync(),
            Transport::PlayPause => session.TryTogglePlayPauseAsync(),
            Transport::Next => session.TrySkipNextAsync(),
        };
        if let Ok(operation) = operation {
            let _ = operation.join();
        }
    }

    fn seek(&self, ticks: i64) {
        let Some(session) = &self.session else { return };
        if let Ok(operation) = session.TryChangePlaybackPositionAsync(ticks) {
            let _ = operation.join();
        }
    }

    fn publish(&mut self) {
        if self.state == self.published {
            return;
        }
        self.published = self.state.clone();
        match self.shared.lock() {
            Ok(mut shared) => *shared = self.state.clone(),
            Err(poisoned) => *poisoned.into_inner() = self.state.clone(),
        }
        let hwnd = HWND(self.hwnd_raw as *mut c_void);
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_APP_SNAPSHOT, WPARAM(0), LPARAM(0));
        }
    }
}

/// Event handlers only queue work; a closed channel (worker gone) is not an error for WinRT.
fn request(sender: &Sender<SmtcRequest>, request: SmtcRequest) -> windows_core::Result<()> {
    let _ = sender.send(request);
    Ok(())
}

/// Waits until `deadline`; false when Shutdown arrived or the channel closed first.
fn wait_unless_shutdown(receiver: &Receiver<SmtcRequest>, deadline: Instant) -> bool {
    loop {
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        match receiver.recv_timeout(deadline - now) {
            Ok(SmtcRequest::Shutdown) | Err(RecvTimeoutError::Disconnected) => return false,
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => return true,
        }
    }
}

fn list_sessions(manager: &Manager) -> Vec<Session> {
    let Ok(sessions) = manager.GetSessions() else { return Vec::new() };
    let count = sessions.Size().unwrap_or(0);
    (0..count).filter_map(|i| sessions.GetAt(i).ok()).collect()
}

fn status_of(session: &Session) -> Option<PlaybackStatus> {
    let status = session.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).ok()?;
    Some(match status {
        WinStatus::Closed => PlaybackStatus::Closed,
        WinStatus::Opened => PlaybackStatus::Opened,
        WinStatus::Changing => PlaybackStatus::Changing,
        WinStatus::Stopped => PlaybackStatus::Stopped,
        WinStatus::Playing => PlaybackStatus::Playing,
        _ => PlaybackStatus::Paused,
    })
}

fn read_timeline_of(session: &Session) -> Option<Timeline> {
    let props = session.GetTimelineProperties().ok()?;
    Some(Timeline {
        start: props.StartTime().ok()?.duration,
        end: props.EndTime().ok()?.duration,
        position: props.Position().ok()?.duration,
        updated_unix_ms: props.LastUpdatedTime().ok().and_then(|t| filetime_to_unix_ms(t.universal_time)),
    })
}

/// Stopped/closed, or paused at its end; a track paused mid-way is not finished. Errors = not finished.
fn is_finished(session: &Session) -> bool {
    let Some(status) = status_of(session) else { return false };
    let Some(timeline) = read_timeline_of(session) else { return false };
    status != PlaybackStatus::Playing && has_ended(status, &timeline)
}

fn read_track(session: &Session) -> MediaText {
    let Ok(props) = session.TryGetMediaPropertiesAsync().and_then(|op| op.join()) else { return MediaText::Keep };
    let title = props.Title().map(|s| s.to_string_lossy()).unwrap_or_default();
    if title.is_empty() {
        return MediaText::Keep;
    }
    let artist = props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default();
    MediaText::Track { title, artist }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_to_unix_ms_converts_1601_ticks() {
        assert_eq!(filetime_to_unix_ms(UNIX_EPOCH_TICKS), Some(0));
        assert_eq!(filetime_to_unix_ms(UNIX_EPOCH_TICKS + 15_000), Some(1));
        assert_eq!(filetime_to_unix_ms(0), None);
    }
}
