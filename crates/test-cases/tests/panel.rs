//! The CLI drives the same scenarios against the Wasmtime Component.
use compasify_app_sdk::testing::scenarios;

#[test]
fn test_cases_native_contract() {
    for mut case in scenarios() {
        let result = test_cases::register()(case.input, &mut case.host);
        assert_eq!(result, case.expected, "{}", case.name);
        assert!(case.host.verified(), "missing or unexpected host call: {}", case.name);
    }
}
