//! Focus timer: idle -> running <-> paused.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    Running(Instant),
    Paused(Duration),
}

pub struct Focus {
    pub minutes: u32,
    total: Duration,
    state: State,
}

impl Focus {
    pub fn new(minutes: u32) -> Focus {
        Focus {
            minutes,
            total: Duration::from_secs(minutes as u64 * 60),
            state: State::Idle,
        }
    }
    /// Picking a preset stops any running session.
    pub fn preset(&mut self, minutes: u32) {
        self.minutes = minutes;
        self.state = State::Idle;
    }
    pub fn active(&self) -> bool {
        self.state != State::Idle
    }
    pub fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }
    pub fn left(&self) -> Duration {
        match self.state {
            State::Idle => Duration::from_secs(self.minutes as u64 * 60),
            State::Running(end) => end.saturating_duration_since(Instant::now()),
            State::Paused(left) => left,
        }
    }
    /// Remaining fraction, 1 at the start.
    pub fn fraction(&self) -> f32 {
        if self.active() {
            self.left().as_secs_f32() / self.total.as_secs_f32()
        } else {
            1.0
        }
    }
    pub fn label(&self) -> String {
        let s = self.left().as_millis().div_ceil(1000);
        format!("{}:{:02}", s / 60, s % 60)
    }
    pub fn toggle(&mut self) {
        self.state = match self.state {
            State::Idle => {
                self.total = self.left();
                State::Running(Instant::now() + self.total)
            }
            State::Running(_) => State::Paused(self.left()),
            State::Paused(left) => State::Running(Instant::now() + left),
        };
    }
    pub fn stop(&mut self) {
        self.state = State::Idle;
    }
    pub fn adjust(&mut self, by: i32) {
        if !self.active() {
            self.minutes = (self.minutes as i32 + by).clamp(1, 180) as u32;
        }
    }
    /// True exactly once, when the running timer reaches zero.
    pub fn finished(&mut self) -> bool {
        if matches!(self.state, State::Running(end) if Instant::now() >= end) {
            self.state = State::Idle;
            return true;
        }
        false
    }
}
