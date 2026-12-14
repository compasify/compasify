//! This explicit test needs a private, disposable local database.
#[test]
#[ignore = "requires APP_ENV=testing and the COMPASIFY_SDK_TEST_* fixture"]
fn postgres_native_contract() {
    compasify_app_sdk::testing::postgres_contract(test_cases::register()).unwrap();
}
