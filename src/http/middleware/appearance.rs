use laravel::http::{Next, middleware};
use laravel::prelude::*;

#[middleware]
pub async fn handle_appearance(request: Request, next: Next) -> Response {
    let appearance = match request.cookie("appearance").as_deref() {
        Some("light") => "light",
        Some("dark") => "dark",
        _ => "system",
    };

    laravel::view::share("appearance", appearance);

    next.run(request).await
}
