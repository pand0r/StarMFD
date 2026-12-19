//! The telemetry message types. The desktop app uses the SDK's; the web client cannot build the
//! SDK crate (tonic transport), so it uses the same schema compiled with plain prost (build.rs).

#[cfg(not(target_arch = "wasm32"))]
pub use sc_telemetry_proto::v1;

#[cfg(any(target_arch = "wasm32", test))]
#[allow(clippy::all, dead_code)]
pub mod web_v1 {
    include!(concat!(env!("OUT_DIR"), "/sc.game.telemetry.v1.rs"));
}

#[cfg(target_arch = "wasm32")]
pub use web_v1 as v1;

#[cfg(test)]
mod tests {
    use prost::Message;

    use crate::demo::{Scenario, Sim};

    /// proto/ is a copy of the SDK's schema: a field missing there would be dropped on the way
    /// to the iPad, and the re-encoded frame would differ.
    #[test]
    fn web_types_carry_every_field_of_the_sdk_frames() {
        let mut sim = Sim::new();
        for s in Scenario::ALL {
            sim.scenario = s;
            for _ in 0..3 {
                let sdk = sim.frame().encode_to_vec();
                let web = super::web_v1::TelemetryStreamResponse::decode(sdk.as_slice()).unwrap();
                assert_eq!(web.encode_to_vec(), sdk, "{s:?}");
            }
        }
    }
}
