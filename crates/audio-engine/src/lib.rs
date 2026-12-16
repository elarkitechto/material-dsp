//! Audio f32 intercalado. El núcleo no depende de dispositivos ni interfaces.
#[cfg(feature = "metering")]
pub mod metering;
#[cfg(feature = "offline")]
pub mod offline;

/// Ganancia lineal sobre memoria del llamador, sin reservas ni recorte.
pub fn apply_gain(samples: &mut [f32], gain: f32) {
    for v in samples {
        *v *= gain;
    }
}
pub fn db(x: f32) -> f32 {
    20. * x.log10()
}
pub fn amp(x: f32) -> f32 {
    10f32.powf(x / 20.)
}

#[test]
fn gain_preserves_headroom_and_silence() {
    let mut x = [-1., 0., 0.5, 1.];
    apply_gain(&mut x, amp(db(2.)));
    assert_eq!(x, [-2., 0., 1., 2.]);
    assert_eq!(db(0.), f32::NEG_INFINITY);
}
