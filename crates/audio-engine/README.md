# audio-engine

Linear gain and decibel conversion on interleaved f32 audio. Gain preserves headroom and does not clip. The optional offline module handles sample conversion and resampling. The metering module adds loudness measurement.

Run each command here to test the dependency-light core and the configuration used by Menta.

    cargo test --locked --no-default-features
    cargo test --locked --all-features
