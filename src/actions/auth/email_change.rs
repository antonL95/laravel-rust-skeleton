use laravel::db;
use laravel::mail;
use laravel::model::update;
use laravel::prelude::*;
use laravel::url;
use sha2::{Digest, Sha256};

use crate::http::handlers::settings::email_changes;
use crate::mail::{EmailChangeConfirmation, EmailChangeNotice};
use crate::models::User;

pub fn email_hash(email: &str) -> String {
    hex::encode(Sha256::digest(email.as_bytes()))
}

pub async fn request_email_change(user: &mut User, new_email: &str) -> laravel::Result<()> {
    let url = url::temporary_signed_route(email_changes::update, 60.minutes(), (user.id, email_hash(new_email)))?;

    let notice = EmailChangeNotice {
        name: user.name.clone(),
        new_email: new_email.to_owned(),
    };

    db::transaction(async |_| {
        update!(user {
            pending_email: new_email
        })
        .await?;

        mail::to(&*user).queue(notice).await?;

        mail::to(new_email).queue(EmailChangeConfirmation { url }).await
    })
    .await
}
