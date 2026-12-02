use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct StripeConfig {
    #[env("STRIPE_KEY")]
    pub key: Option<String>,
    #[env("STRIPE_SECRET")]
    pub secret: Option<String>,
    #[env("STRIPE_WEBHOOK_SECRET")]
    pub webhook_secret: Option<String>,
    #[env("STRIPE_CURRENCY")]
    pub currency: Option<String>,
    #[env("STRIPE_CURRENCY_LOCALE")]
    pub currency_locale: Option<String>,
}
