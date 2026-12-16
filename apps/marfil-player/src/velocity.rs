pub(crate) const CURVES: [&str; 6] = [
    "Mild",
    "Moderate",
    "Medium",
    "Maximum",
    "Upper Bias",
    "Power",
];

pub(crate) struct VelocityCurve {
    kind: usize,
    hardness: f32,
    minimum: u8,
    maximum: u8,
}

impl VelocityCurve {
    pub(crate) fn new(kind: usize, hardness: f32, minimum: u8, maximum: u8) -> Self {
        let normalized = f64::from((hardness.clamp(-1., 1.) + 1.) * 0.5);
        Self {
            kind: kind.min(CURVES.len() - 1),
            hardness: (((normalized * 400.0).round() * 0.5 - 100.0) * f64::from(0.01f32)) as f32,
            minimum,
            maximum,
        }
    }

    pub(crate) fn map(&self, input: f64) -> f64 {
        // Match the six mappings in Marfil’s VelocityCurve.
        let hardness = f64::from(self.hardness);
        let minimum = f64::from(self.minimum);
        let span = f64::from(self.maximum) - minimum;
        let pi = f64::from(f32::from_bits(0x40490fdb));
        let x = ((input - minimum) / span).clamp(0.0, 1.0);
        let x = if x.is_nan() { 1.0 } else { x };
        match self.kind {
            0 => x + (x - x.powi(4)) * hardness * f64::from(0.33333334f32),
            1 => x + (x - x.powi(3)) * hardness * 0.5,
            2 => x + (x - x * x) * hardness,
            3 => x + (pi * x).sin() * hardness * f64::from(0.31830987f32),
            4 => {
                let divisor = if hardness > 0.0 {
                    f64::from(f32::from_bits(0x4116cbe4))
                } else {
                    pi
                };
                x + (pi * x.powi(3)).sin() * hardness / divisor
            }
            5 => {
                let shape = 8.0f64.powf(-hardness) as f32;
                f64::from(x as f32).powf(f64::from(shape))
            }
            _ => unreachable!("Velocity curve type must be 0 through 5"),
        }
    }

    pub(crate) fn table(&self) -> [u8; 128] {
        std::array::from_fn(|input| (self.map(input as f64) * 127.0 + 0.5).floor() as u8)
    }
}
