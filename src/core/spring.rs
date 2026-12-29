//! Gedämpfte Feder 0 → 1 in geschlossener Form und die Kurven der übrigen Bewegungen.
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub response: f64,
    pub damping: f64,
}
impl Spring {
    pub const fn new(response: f64, damping: f64) -> Self {
        Self { response, damping }
    }
    pub fn value(self, t: f64) -> f64 {
        if t <= 0. {
            return 0.;
        }
        let omega = 2. * std::f64::consts::PI / self.response;
        if self.damping >= 1. {
            return 1. - (-omega * t).exp() * (1. + omega * t);
        }
        let decay = self.damping * omega;
        let damped = omega * (1. - self.damping * self.damping).sqrt();
        1. - (-decay * t).exp() * ((damped * t).cos() + decay / damped * (damped * t).sin())
    }
    /// Abstand zur Ruhe nach `t`, wenn die Bewegung mit Abstand `x` und Geschwindigkeit `v` beginnt; nur für Dämpfung unter 1.
    pub fn left(self, x: f64, v: f64, t: f64) -> f64 {
        let omega = 2. * std::f64::consts::PI / self.response;
        let decay = self.damping * omega;
        let damped = omega * (1. - self.damping * self.damping).max(1e-6).sqrt();
        let t = t.max(0.);
        (-decay * t).exp() * (x * (damped * t).cos() + (v + decay * x) / damped * (damped * t).sin())
    }
    /// Letzter Zeitpunkt mit mehr als einem halben Prozent Abstand zur Ruhe.
    pub fn settle_time(self) -> f64 {
        let (mut last, mut t) = (0., 0.);
        while t < 3. {
            if (1. - self.value(t)).abs() > 0.005 {
                last = t;
            }
            t += 0.002;
        }
        last + 0.002
    }
}

/// Kurven wie die gleichnamigen WPF-Klassen, t in 0..1.
pub mod ease {
    pub fn linear(t: f64) -> f64 {
        t.clamp(0., 1.)
    }
    pub fn cubic_in(t: f64) -> f64 {
        t.clamp(0., 1.).powi(3)
    }
    pub fn cubic_out(t: f64) -> f64 {
        1. - (1. - t.clamp(0., 1.)).powi(3)
    }
    pub fn cubic_in_out(t: f64) -> f64 {
        let t = t.clamp(0., 1.);
        if t < 0.5 { 4. * t * t * t } else { 1. - (-2. * t + 2.).powi(3) / 2. }
    }
    pub fn sine_in(t: f64) -> f64 {
        1. - (std::f64::consts::FRAC_PI_2 * (1. - (1. - t.clamp(0., 1.)))).cos()
    }
    pub fn sine_out(t: f64) -> f64 {
        1. - sine_in(1. - t.clamp(0., 1.))
    }
    pub fn sine_in_out(t: f64) -> f64 {
        let t = t.clamp(0., 1.);
        if t < 0.5 { sine_in(t * 2.) / 2. } else { 1. - sine_in((1. - t) * 2.) / 2. }
    }
    fn back(t: f64, amplitude: f64) -> f64 {
        t * t * t - t * amplitude * (std::f64::consts::PI * t).sin()
    }
    pub fn back_out(t: f64, amplitude: f64) -> f64 {
        1. - back(1. - t.clamp(0., 1.), amplitude)
    }
    pub fn back_in_out(t: f64, amplitude: f64) -> f64 {
        let t = t.clamp(0., 1.);
        if t < 0.5 { back(t * 2., amplitude) / 2. } else { 1. - back((1. - t) * 2., amplitude) / 2. }
    }
    pub fn smootherstep(t: f64) -> f64 {
        let t = t.clamp(0., 1.);
        t * t * t * (t * (t * 6. - 15.) + 10.)
    }
    pub fn smoothstep(t: f64) -> f64 {
        let t = t.clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
}
