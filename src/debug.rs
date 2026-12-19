//! Debug statistics over time: history for the sparklines, and a heuristic for "the server is
//! in trouble / about to crash" built from what the game reports (no direct crash signal exists).

use std::collections::VecDeque;

use sc_telemetry_proto::v1::GameDebugInfo;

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
    /// Why, as German UI texts (translated with `tr`).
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
const HITCHES_PER_30S: u32 = 5;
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
            }
            if s.fps < SERVER_FPS_DEAD {
                self.dead_since.get_or_insert(t);
            } else {
                self.dead_since = None;
            }
            if self.hitches.back().is_none_or(|(_, h)| *h != s.hitch_count) {
                self.hitches.push_back((t, s.hitch_count));
            }
            while self.hitches.front().is_some_and(|(at, _)| t - at > 30.0) {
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
            critical.push("Server meldet keine neuen Werte");
        }
        if longer(self.dead_since, DEAD_FOR) {
            critical.push("Server-FPS seit Sekunden nahe 0");
        }
        if longer(self.rx_low_since, RX_LOW_FOR) {
            critical.push("Kaum Daten vom Server");
        }
        if longer(self.network_lost_since, 3.0) {
            critical.push("Verbindung zum Server verloren");
        }
        if self.universe.is_some_and(|(_, at)| t - at >= FROZEN_FOR) {
            critical.push("Universums-Uhr steht");
        }
        if let Some(n) = &d.network {
            if n.packet_loss_percent >= LOSS_DEAD {
                critical.push("Sehr hoher Paketverlust");
            } else if n.packet_loss_percent >= LOSS_HIGH {
                strained.push("Paketverlust");
            }
            if n.ping_ms >= PING_HIGH {
                strained.push("Hoher Ping");
            }
        }
        if let Some(s) = &d.server {
            if s.fps < SERVER_FPS_LOW && !longer(self.dead_since, DEAD_FOR) {
                strained.push("Server-FPS niedrig");
            }
            if s.max_frame_time_ms >= LONG_FRAME_MS {
                strained.push("Sehr lange Server-Frames");
            }
        }
        if let (Some((_, first)), Some((_, last))) = (self.hitches.front(), self.hitches.back()) {
            if last.saturating_sub(*first) >= HITCHES_PER_30S {
                strained.push("Viele Server-Hänger");
            }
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
    use sc_telemetry_proto::v1::{NetworkStats, ServerPerformance};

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
        assert!(h.reasons.contains(&"Server-FPS seit Sekunden nahe 0"));
    }

    #[test]
    fn frozen_server_stats_or_silent_link_are_critical() {
        let mut m = Monitor::default();
        for k in 0..=25 {
            m.update(Some(&info(30.0, k * 1000, 200_000)), true, k as f64);
        }
        assert!(m.health(25.0).unwrap().reasons.contains(&"Server meldet keine neuen Werte"));

        let mut m = Monitor::default();
        for k in 0..=6 {
            m.update(Some(&info(30.0 + k as f32, k * 1000, 100)), true, k as f64);
        }
        assert_eq!(m.health(6.0).unwrap().level, Level::Critical);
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
