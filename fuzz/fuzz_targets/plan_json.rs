#![no_main]

use kitx9_sweep_core::Plan;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(plan) = serde_json::from_slice::<Plan>(data) else {
        return;
    };

    let verified = plan.verify_hash();
    let _ = plan.compute_hash();
    let _ = plan.plan_hash.confirmation_code();
    let _ = plan.is_expired(plan.created_at);

    if verified {
        let json = serde_json::to_string(&plan).expect("deserialized Plan must serialize");
        let roundtrip: Plan =
            serde_json::from_str(&json).expect("serialized Plan must deserialize");
        assert!(roundtrip.verify_hash());
    }

    let rebuilt = Plan::new(plan.os, plan.created_at, plan.items);
    assert!(rebuilt.verify_hash());
});
