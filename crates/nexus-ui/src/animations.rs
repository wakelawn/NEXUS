//! Analytic underdamped spring: stiffness 260, damping 28, mass 1.
pub struct Spring {
    pub value: f64,
    pub target: f64,
    velocity: f64,
}

impl Spring {
    pub fn new(value: f64) -> Self {
        Self {
            value,
            target: value,
            velocity: 0.0,
        }
    }

    pub fn snap(&mut self) {
        self.value = self.target;
        self.velocity = 0.0;
    }

    pub fn advance(&mut self, seconds: f64) -> bool {
        let decay_rate = 14.0;
        let frequency = 8.0;
        let offset = self.value - self.target;
        let coefficient = (self.velocity + decay_rate * offset) / frequency;
        let (sin, cos) = (frequency * seconds).sin_cos();
        let decay = (-decay_rate * seconds).exp();
        let wave = offset * cos + coefficient * sin;
        self.value = self.target + decay * wave;
        self.velocity =
            decay * (frequency * (coefficient * cos - offset * sin) - decay_rate * wave);
        if (self.value - self.target).abs() < 0.005 && self.velocity.abs() < 0.08 {
            self.snap();
            false
        } else {
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_is_frame_independent_and_can_retarget() {
        let mut fine = Spring::new(180.0);
        let mut coarse = Spring::new(180.0);
        fine.target = 460.0;
        coarse.target = 460.0;
        for _ in 0..12 {
            fine.advance(1.0 / 60.0);
        }
        coarse.advance(0.2);
        assert!((fine.value - coarse.value).abs() < 1e-8);
        fine.target = 300.0;
        assert!(fine.advance(1.0 / 60.0));
        assert!(!fine.advance(1.0));
        assert_eq!(fine.value, 300.0);
    }
}
