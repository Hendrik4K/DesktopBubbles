//! Zeitgewichtete Beobachtung der Rechenzeit.
use std::collections::VecDeque;

pub struct CpuSeries {
    processors: usize,
    history: VecDeque<f64>,
    last: Option<(f64, f64)>,
    variance_sum: f64,
    pub active_seconds: f64,
    pub mean: f64,
    pub current: f64,
    pub samples: usize,
    pub working_set: i64,
}
impl CpuSeries {
    pub fn new(processors: usize) -> Self {
        Self { processors, history: VecDeque::new(), last: None, variance_sum: 0., active_seconds: 0., mean: 0., current: 0., samples: 0, working_set: 0 }
    }
    pub fn spread(&self) -> f64 {
        if self.active_seconds > 0. { (self.variance_sum / self.active_seconds).max(0.).sqrt() } else { 0. }
    }
    pub fn history(&self) -> &VecDeque<f64> {
        &self.history
    }
    pub fn pause(&mut self) {
        self.last = None;
    }
    pub fn observe(&mut self, wall: f64, cpu: f64, working_set: i64) -> bool {
        if !wall.is_finite() || !cpu.is_finite() || wall < 0. || cpu < 0. {
            return false;
        }
        self.working_set = working_set.max(0);
        let Some((last_wall, last_cpu)) = self.last else {
            self.last = Some((wall, cpu));
            return false;
        };
        let (duration, used) = (wall - last_wall, cpu - last_cpu);
        if duration <= 0. {
            return false;
        }
        self.last = Some((wall, cpu));
        if used < 0. {
            return false;
        }
        self.current = (used / duration / self.processors.max(1) as f64 * 100.).clamp(0., 100.);
        let weight = self.active_seconds + duration;
        let difference = self.current - self.mean;
        self.mean += duration / weight * difference;
        self.variance_sum += duration * difference * (self.current - self.mean);
        self.active_seconds = weight;
        self.samples += 1;
        self.history.push_back(self.current);
        if self.history.len() > 90 {
            self.history.pop_front();
        }
        true
    }
}
