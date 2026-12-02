use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("stripe_id").nullable().unique();
            table.string("pm_type").nullable();
            table.string("pm_last_four").length(4).nullable();
            table.timestamp("trial_ends_at").nullable();
        })
        .await?;

    tx.schema()
        .create("stripe_products", |table| {
            table.id();
            table.string("stripe_id").unique();
            table.string("name");
            table.text("description").nullable();
            table.string("price_id");
            table.big_integer("price");
            table.string("currency").length(3);
            table.jsonb("metadata").default(db::raw!("'{{}}'::jsonb"));
            table.jsonb("features").default(db::raw!("'[]'::jsonb"));
            table.boolean("recurring").default(true);
            table.boolean("active").default(true);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("checkouts", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("stripe_session_id").nullable().unique();
            table.string("price_id");
            table.string("status").default("open");
            table.timestamps();

            table.index(["user_id", "status"]);
        })
        .await?;

    tx.schema()
        .create("subscriptions", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("type");
            table.string("stripe_id").unique();
            table.string("stripe_status");
            table.string("stripe_price").nullable();
            table.integer("quantity").nullable();
            table.timestamp("trial_ends_at").nullable();
            table.timestamp("ends_at").nullable();
            table.timestamps();

            table.index(["user_id", "stripe_status"]);
        })
        .await?;

    tx.schema()
        .create("subscription_items", |table| {
            table.id();
            table.foreign_id("subscription_id").constrained().cascade_on_delete();
            table.string("stripe_id").unique();
            table.string("stripe_product");
            table.string("stripe_price");
            table.integer("quantity").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("stripe_events", |table| {
            table.id();
            table.string("stripe_event_id").unique();
            table.string("event_type");
            table.timestamp("processed_at");
            table.timestamps();
        })
        .await
}
