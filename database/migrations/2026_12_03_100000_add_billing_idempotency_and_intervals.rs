use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table
                .uuid("stripe_customer_key")
                .default(db::raw!("gen_random_uuid()"))
                .unique();
        })
        .await?;

    tx.schema()
        .alter("checkouts", |table| {
            table
                .uuid("idempotency_key")
                .default(db::raw!("gen_random_uuid()"))
                .unique();
        })
        .await?;

    tx.schema()
        .alter("stripe_products", |table| {
            table.string("interval").length(10).default("month");
            table.integer("interval_count").default(1);
        })
        .await
}
