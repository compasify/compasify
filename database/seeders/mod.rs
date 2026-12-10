mod organizations;

pub use organizations::organizations;

use laravel::db::seeder;

#[seeder(default, without_events)]
pub async fn database() -> laravel::Result<()> {
    organizations().await?;

    Ok(())
}
