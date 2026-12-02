use laravel::broadcast::Channels;
use laravel::prelude::*;

use crate::models::User;

pub fn routes(channel: &mut Channels) {
    channel.private(
        "users.{id}",
        async |Authenticated(user): Authenticated<User>, Params(id): Params<i64>| user.id == id,
    );
}
