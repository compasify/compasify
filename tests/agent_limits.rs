use app::services::agent_limits::{Admission, Outcome, reserve, settle};
use laravel::testing::prelude::*;

#[laravel::test(app = app::testing::create)]
async fn upper_bound_is_reserved_for_account_and_project_and_settled_once(_app: Application) -> laravel::Result<()> {
    assert_eq!(reserve(512, 10, "first", 40_000).await?, Admission::Reserved);
    assert_eq!(reserve(512, 10, "first", 40_000).await?, Admission::AlreadyReserved);
    assert_eq!(reserve(512, 11, "blocked", 10_001).await?, Admission::BudgetExhausted);
    assert!(settle(512, 10, "first", Outcome::Success { actual: 900 }).await?);
    assert!(!settle(512, 10, "first", Outcome::Success { actual: 0 }).await?);
    assert_eq!(reserve(512, 11, "second", 49_100).await?, Admission::Reserved);
    assert!(settle(512, 11, "second", Outcome::Unknown).await?);
    assert_eq!(
        reserve(512, 12, "unknown-retained", 1).await?,
        Admission::BudgetExhausted
    );
    assert_eq!(reserve(513, 11, "independent", 1).await?, Admission::Reserved);
    Ok(())
}

#[laravel::test(app = app::testing::create)]
async fn five_consecutive_failed_steps_open_the_account_circuit(_app: Application) -> laravel::Result<()> {
    for n in 1..=5 {
        let operation = format!("failure-{n}");
        assert_eq!(reserve(515, 15, &operation, 100).await?, Admission::Reserved);
        assert!(settle(515, 15, &operation, Outcome::Failed { actual: Some(0) }).await?);
    }
    assert_eq!(reserve(515, 15, "sixth", 100).await?, Admission::CircuitOpen);
    assert_eq!(reserve(515, 16, "different-account", 100).await?, Admission::Reserved);
    Ok(())
}
