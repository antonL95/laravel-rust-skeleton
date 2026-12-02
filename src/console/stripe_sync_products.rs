use laravel::console::{Console, command};
use laravel::container::Inject;

use crate::actions::billing;
use crate::services::stripe::Stripe;

/// Sync the active Stripe products and their default prices...
#[command("stripe:sync-products")]
async fn sync_products(console: &mut Console, stripe: Inject<Stripe>) -> laravel::Result<()> {
    let synced = billing::sync_products(&stripe).await?;

    console.line(format!("Synced {synced} Stripe products."));

    Ok(())
}
