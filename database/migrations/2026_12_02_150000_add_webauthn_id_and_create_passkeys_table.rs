use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table
                .uuid("webauthn_id")
                .default(db::raw!("gen_random_uuid()"))
                .unique();
        })
        .await?;

    tx.schema()
        .create("passkeys", |table| {
            table.id();
            table.uuid("uuid").unique();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("name").length(100);
            table.text("credential_id").unique();
            table.jsonb("data");
            table.string("authenticator").nullable();
            table.timestamp("last_used_at").nullable();
            table.timestamps();
        })
        .await
}
