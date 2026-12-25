//! Debug statistics over time: history for the sparklines, and a heuristic for "the server is
//! in trouble / about to crash" built from what the game reports (no direct crash signal exists).

use std::collections::VecDeque;

use crate::proto::v1::GameDebugInfo;

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub fps: f32,
    pub server_fps: Option<f32>,
    pub ping: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Strained,
    Critical,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Health {
    pub level: Level,
    /// Why, as UI texts (translated with `tr`).
    pub reasons: Vec<&'static str>,
}

// shortcut: thresholds are educated guesses from normal shard behaviour; tune them once real crash data is logged.
const SERVER_FPS_LOW: f32 = 6.0;
const SERVER_FPS_DEAD: f32 = 1.5;
const DEAD_FOR: f64 = 10.0;
const FROZEN_FOR: f64 = 20.0;
const RX_LOW_BITS: u32 = 1_000;
const RX_LOW_FOR: f64 = 5.0;
const PING_HIGH: f32 = 300.0;
const LOSS_HIGH: f32 = 5.0;
const LOSS_DEAD: f32 = 25.0;
pub const HITCHES_PER_30S: u32 = 5;
const LONG_FRAME_MS: f32 = 1_000.0;
/// Seconds kept for the sparklines (one sample a second).
const HISTORY: usize = 120;

#[derive(Default)]
pub struct Monitor {
    pub samples: VecDeque<Sample>,
    /// NVIDIA Smooth Motion / frame generation: the screen shows twice the rendered frames.
    pub smooth: bool,
    latest: Option<GameDebugInfo>,
    last_sample: f64,
    last_seen: Option<f64>,
    server: Option<((f32, f32, f32, u32), f64)>,
    universe: Option<(i64, f64)>,
    rx_low_since: Option<f64>,
    dead_since: Option<f64>,
    had_network: bool,
    network_lost_since: Option<f64>,
    /// When a server report came in, and the hitches it counted. Reports without any are left out.
    hitches: VecDeque<(f64, u32)>,
}

impl Monitor {
    pub fn latest(&self) -> Option<&GameDebugInfo> {
        self.latest.as_ref()
    }

    /// Multiplier for displayed client fps.
    pub fn fps_factor(&self) -> f32 {
        if self.smooth { 2.0 } else { 1.0 }
    }

    /// Feed the debug block of the newest frame; `t` in seconds.
    pub fn update(&mut self, d: Option<&GameDebugInfo>, in_game: bool, t: f64) {
        let Some(d) = d.filter(|_| in_game) else {
            if !in_game {
                // menu or loading: start fresh next session
                *self = Monitor { smooth: self.smooth, ..Default::default() };
            }
            return;
        };
        self.last_seen = Some(t);
        if let Some(s) = &d.server {
            let key = (s.fps, s.min_frame_time_ms, s.max_frame_time_ms, s.hitch_count);
            if self.server.is_none_or(|(k, _)| k != key) {
                self.server = Some((key, t));
                // a new report: its count covers only the second since the one before (seen in the game, 5.0.4)
                if s.hitch_count > 0 {
                    self.hitches.push_back((t, s.hitch_count));
                }
            }
            if s.fps < SERVER_FPS_DEAD {
                self.dead_since.get_or_insert(t);
            } else {
                self.dead_since = None;
            }
            while self.hitches.front().is_some_and(|(at, _)| t - at >= HISTORY as f64) {
                self.hitches.pop_front();
            }
        }
        if self.universe.is_none_or(|(u, _)| u != d.universe_time_unix_ms) {
            self.universe = Some((d.universe_time_unix_ms, t));
        }
        match &d.network {
            Some(n) => {
                self.had_network = true;
                self.network_lost_since = None;
                if n.bits_per_second_in < RX_LOW_BITS {
                    self.rx_low_since.get_or_insert(t);
                } else {
                    self.rx_low_since = None;
                }
            }
            None if self.had_network => {
                self.network_lost_since.get_or_insert(t);
            }
            None => {}
        }
        if t - self.last_sample >= 1.0 {
            self.last_sample = t;
            self.samples.push_back(Sample {
                fps: d.fps,
                server_fps: d.server.as_ref().map(|s| s.fps),
                ping: d.network.as_ref().map(|n| n.ping_ms),
            });
            if self.samples.len() > HISTORY {
                self.samples.pop_front();
            }
        }
        self.latest = Some(d.clone());
    }

    /// Server hitches in the last `secs` seconds (at most `HISTORY`), summed over the server's reports.
    /// Covers less while the monitor is younger than `secs`.
    pub fn hitches_in(&self, secs: f64) -> u32 {
        let Some(now) = self.last_seen else { return 0 };
        self.hitches.iter().filter(|(at, _)| now - at < secs).map(|(_, n)| n).sum()
    }

    /// `None` while there is nothing to judge (no debug info, not in game, data too old).
    pub fn health(&self, t: f64) -> Option<Health> {
        let d = self.latest.as_ref()?;
        if t - self.last_seen? > 5.0 {
            return None;
        }
        let mut critical = Vec::new();
        let mut strained = Vec::new();
        let longer = |since: Option<f64>, secs: f64| since.is_some_and(|s| t - s >= secs);

        if self.server.is_some_and(|(_, at)| t - at >= FROZEN_FOR) {
            critical.push("Server reports no new values");
        }
        if longer(self.dead_since, DEAD_FOR) {
            critical.push("Server FPS near 0 for seconds");
        }
        if longer(self.rx_low_since, RX_LOW_FOR) {
            critical.push("Hardly any data from the server");
        }
        if longer(self.network_lost_since, 3.0) {
            critical.push("Connection to the server lost");
        }
        if self.universe.is_some_and(|(_, at)| t - at >= FROZEN_FOR) {
            critical.push("Universe clock stopped");
        }
        if let Some(n) = &d.network {
            if n.packet_loss_percent >= LOSS_DEAD {
                critical.push("Very high packet loss");
            } else if n.packet_loss_percent >= LOSS_HIGH {
                strained.push("Packet loss");
            }
            if n.ping_ms >= PING_HIGH {
                strained.push("High ping");
            }
        }
        if let Some(s) = &d.server {
            if s.fps < SERVER_FPS_LOW && !longer(self.dead_since, DEAD_FOR) {
                strained.push("Low server FPS");
            }
            if s.max_frame_time_ms >= LONG_FRAME_MS {
                strained.push("Very long server frames");
            }
        }
        if self.hitches_in(30.0) >= HITCHES_PER_30S {
            strained.push("Many server hitches");
        }
        Some(if !critical.is_empty() {
            Health { level: Level::Critical, reasons: critical }
        } else if !strained.is_empty() {
            Health { level: Level::Strained, reasons: strained }
        } else {
            Health { level: Level::Ok, reasons: vec![] }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::v1::{NetworkStats, ServerPerformance};

    fn info(server_fps: f32, universe: i64, rx: u32) -> GameDebugInfo {
        GameDebugInfo {
            fps: 60.0,
            server: Some(ServerPerformance { fps: server_fps, min_frame_time_ms: 30.0, max_frame_time_ms: 50.0, hitch_count: 0 }),
            network: Some(NetworkStats { ping_ms: 40.0, packet_loss_percent: 0.0, bits_per_second_in: rx, bits_per_second_out: 1 }),
            universe_time_unix_ms: universe,
            ..Default::default()
        }
    }

    #[test]
    fn healthy_shard_is_ok() {
        let mut m = Monitor::default();
        for k in 0..30 {
            // values move a little every second, like a live server
            m.update(Some(&info(28.0 + (k % 3) as f32, k * 1000, 200_000)), true, k as f64);
        }
        assert_eq!(m.health(29.0).unwrap().level, Level::Ok);
    }

    #[test]
    fn low_server_fps_is_strained_and_near_zero_for_long_is_critical() {
        let mut m = Monitor::default();
        m.update(Some(&info(4.0, 0, 200_000)), true, 0.0);
        assert_eq!(m.health(0.0).unwrap().level, Level::Strained);
        for k in 1..=12 {
            m.update(Some(&info(0.5 + k as f32 * 0.01, k * 1000, 200_000)), true, k as f64);
        }
        let h = m.health(12.0).unwrap();
        assert_eq!(h.level, Level::Critical);
        assert!(h.reasons.contains(&"Server FPS near 0 for seconds"));
    }

    #[test]
    fn frozen_server_stats_or_silent_link_are_critical() {
        let mut m = Monitor::default();
        for k in 0..=25 {
            m.update(Some(&info(30.0, k * 1000, 200_000)), true, k as f64);
        }
        assert!(m.health(25.0).unwrap().reasons.contains(&"Server reports no new values"));

        let mut m = Monitor::default();
        for k in 0..=6 {
            m.update(Some(&info(30.0 + k as f32, k * 1000, 100)), true, k as f64);
        }
        assert_eq!(m.health(6.0).unwrap().level, Level::Critical);
    }

    #[test]
    fn hitches_count_per_window() {
        let mut m = Monitor::default();
        // one report a second, repeated in every frame; every tenth counts two hitches, the others none
        for k in 0..=150 * 20 {
            let s = k / 20;
            let mut d = info(30.0 + (s % 3) as f32, s * 1000, 200_000);
            d.server.as_mut().unwrap().hitch_count = if s % 10 == 5 { 2 } else { 0 };
            m.update(Some(&d), true, k as f64 / 20.0);
        }
        assert_eq!((m.hitches_in(30.0), m.hitches_in(60.0), m.hitches_in(120.0)), (6, 12, 24));
        assert_eq!(m.health(150.0).unwrap().reasons, ["Many server hitches"]);
    }

    #[test]
    fn nothing_to_judge_without_recent_data() {
        let mut m = Monitor::default();
        assert!(m.health(0.0).is_none());
        m.update(Some(&info(30.0, 0, 200_000)), true, 0.0);
        assert!(m.health(10.0).is_none());
        m.update(None, false, 11.0);
        assert!(m.latest().is_none());
    }
}
