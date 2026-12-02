use hmac::{Hmac, KeyInit, Mac};
use laravel::config::Section;
use laravel::container::singleton;
use laravel::http::client::{self, PendingRequest};
use laravel::prelude::*;
use serde_json::Value;
use sha2::Sha256;
use subtle::ConstantTimeEq;

use crate::config::services::StripeConfig;

pub const API_VERSION: &str = "2026-03-25.dahlia";

const API_BASE: &str = "https://api.stripe.com";
const REQUEST_TIMEOUT_SECONDS: i64 = 10;
const PAGE_SIZE: &str = "100";
const SIGNATURE_TOLERANCE_SECONDS: u64 = 300;

pub type Params = Vec<(String, String)>;

pub struct Stripe {
    config: StripeConfig,
}

#[singleton]
async fn stripe(config: Section<StripeConfig>) -> laravel::Result<Stripe> {
    Ok(Stripe {
        config: (*config).clone(),
    })
}

impl Stripe {
    pub fn publishable_key(&self) -> Option<&str> {
        self.config.key.as_deref().filter(|key| !key.is_empty())
    }

    pub fn currency_locale(&self) -> &str {
        self.config
            .currency_locale
            .as_deref()
            .filter(|locale| !locale.is_empty())
            .unwrap_or("en")
    }

    pub fn webhook_secret(&self) -> Option<&str> {
        self.config
            .webhook_secret
            .as_deref()
            .filter(|secret| !secret.is_empty())
    }

    pub fn verify_webhook(&self, payload: &[u8], header: &str) -> bool {
        let Some(secret) = self.webhook_secret() else {
            return false;
        };

        verify_signature(payload, header, secret, laravel::now().timestamp().as_second())
    }

    pub async fn list_products(&self) -> laravel::Result<Vec<Value>> {
        self.list(
            "/v1/products",
            vec![
                ("active".into(), "true".into()),
                ("expand[]".into(), "data.default_price".into()),
            ],
        )
        .await
    }

    pub async fn create_customer(&self, params: Params, idempotency_key: &str) -> laravel::Result<Value> {
        self.post("/v1/customers", params, idempotency_key).await
    }

    pub async fn create_checkout_session(&self, params: Params, idempotency_key: &str) -> laravel::Result<Value> {
        self.post("/v1/checkout/sessions", params, idempotency_key).await
    }

    pub async fn retrieve_checkout_session(&self, id: &str) -> laravel::Result<Value> {
        self.get("/v1/checkout/sessions/{id}", id, Vec::new()).await
    }

    pub async fn expire_checkout_session(&self, id: &str) -> laravel::Result<Value> {
        let idempotency_key = format!("expire-{id}");

        self.request()?
            .post("/v1/checkout/sessions/{id}/expire")
            .url_parameters([("id", id)])
            .header("Idempotency-Key", &idempotency_key)
            .form(Params::new())
            .await?
            .json()
            .map_err(Into::into)
    }

    pub async fn create_portal_session(
        &self,
        customer: &str,
        return_url: &str,
        idempotency_key: &str,
    ) -> laravel::Result<Value> {
        self.post(
            "/v1/billing_portal/sessions",
            vec![
                ("customer".into(), customer.into()),
                ("return_url".into(), return_url.into()),
            ],
            idempotency_key,
        )
        .await
    }

    pub async fn retrieve_subscription(&self, id: &str) -> laravel::Result<Value> {
        self.get("/v1/subscriptions/{id}", id, Vec::new()).await
    }

    pub async fn list_subscriptions(&self, customer: &str) -> laravel::Result<Vec<Value>> {
        self.list("/v1/subscriptions", vec![("customer".into(), customer.into())])
            .await
    }

    pub async fn cancel_subscription(&self, id: &str) -> laravel::Result<()> {
        let response = self
            .client()?
            .delete("/v1/subscriptions/{id}")
            .url_parameters([("id", id)])
            .await?;

        if response.status() == 404 {
            return Ok(());
        }

        response.ensure_successful()?;

        Ok(())
    }

    pub async fn retrieve_payment_method(&self, id: &str) -> laravel::Result<Value> {
        self.get("/v1/payment_methods/{id}", id, Vec::new()).await
    }

    fn request(&self) -> laravel::Result<PendingRequest> {
        Ok(self.client()?.ensure_successful())
    }

    fn client(&self) -> laravel::Result<PendingRequest> {
        let secret = self
            .config
            .secret
            .as_deref()
            .filter(|secret| !secret.is_empty())
            .ok_or_else(|| laravel::abort_with(503, "Billing is not available right now."))?;

        Ok(client::base_url(API_BASE)
            .token(secret)
            .header("Stripe-Version", API_VERSION)
            .timeout(REQUEST_TIMEOUT_SECONDS.seconds())
            .accept_json())
    }

    async fn get(&self, path: &str, id: &str, query: Params) -> laravel::Result<Value> {
        self.request()?
            .get(path)
            .url_parameters([("id", id)])
            .query(query)
            .await?
            .json()
            .map_err(Into::into)
    }

    async fn post(&self, path: &str, params: Params, idempotency_key: &str) -> laravel::Result<Value> {
        self.request()?
            .post(path)
            .header("Idempotency-Key", idempotency_key)
            .form(params)
            .await?
            .json()
            .map_err(Into::into)
    }

    async fn list(&self, path: &str, params: Params) -> laravel::Result<Vec<Value>> {
        let mut items = Vec::new();
        let mut starting_after: Option<String> = None;

        loop {
            let mut query = params.clone();
            query.push(("limit".into(), PAGE_SIZE.into()));

            if let Some(cursor) = &starting_after {
                query.push(("starting_after".into(), cursor.clone()));
            }

            let page: Value = self.request()?.get(path).query(query).await?.json()?;

            let data = page["data"].as_array().cloned().unwrap_or_default();
            let has_more = page["has_more"].as_bool().unwrap_or(false);

            starting_after = data.last().and_then(|item| item["id"].as_str()).map(str::to_owned);
            items.extend(data);

            if !has_more || starting_after.is_none() {
                return Ok(items);
            }
        }
    }
}

pub fn sign_payload(payload: &[u8], timestamp: i64, secret: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");

    mac.update(timestamp.to_string().as_bytes());
    mac.update(b".");
    mac.update(payload);

    hex::encode(mac.finalize().into_bytes())
}

pub fn verify_signature(payload: &[u8], header: &str, secret: &str, now: i64) -> bool {
    if secret.is_empty() {
        return false;
    }

    let mut timestamp = None;
    let mut signatures = Vec::new();

    for part in header.split(',') {
        match part.trim().split_once('=') {
            Some(("t", value)) => timestamp = value.parse::<i64>().ok(),
            Some(("v1", value)) => signatures.push(value),
            _ => {}
        }
    }

    let Some(timestamp) = timestamp else {
        return false;
    };

    if now.abs_diff(timestamp) > SIGNATURE_TOLERANCE_SECONDS {
        return false;
    }

    let expected = sign_payload(payload, timestamp, secret);

    signatures.iter().fold(false, |matched, signature| {
        matched | bool::from(signature.as_bytes().ct_eq(expected.as_bytes()))
    })
}
