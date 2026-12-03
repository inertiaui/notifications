//! Compiles every `rust [Laravel Rust]` example in `docs/`, which `build.rs` extracts.
#![cfg(feature = "database-sqlite")]

include!(concat!(env!("OUT_DIR"), "/documentation.rs"));

// The application's models, middleware, forms and notifications, which the examples use by name.

use inertiaui_notifications::{Inbox, InboxDelivery, InboxMessage};
use inertiaui_notifications_core::NotificationCenter;
use inertiaui_notifications_core::digest::DigestItem;
use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::{Password, PasswordHash};
use laravel::inertia::{self, RootPage};
use laravel::time::Timestamp;
use laravel::view::Html;

#[laravel::model::model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub is_admin: bool,
    pub plan: String,
    pub current_team_id: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl User {
    pub fn on_trial(&self) -> bool {
        self.plan == "trial"
    }
}

#[derive(Debug)]
pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    fn root_view(&self, page: &RootPage<'_>) -> laravel::Result<Html> {
        Ok(Html::raw(format!(
            "<!doctype html><html><head>{}</head><body>{}</body></html>",
            page.head(),
            page.body()
        )))
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(Debug)]
pub struct Credentials {
    #[validate(required, email)]
    pub email: String,
    #[validate(required)]
    pub password: Password,
}

#[derive(Debug)]
pub struct InvoicePaid {
    pub invoice_id: i64,
    pub number: String,
}

#[laravel::notification]
impl InvoicePaid {
    #[via(Inbox)]
    fn inbox(&self, _: &User) -> InboxDelivery {
        InboxDelivery::new(
            "invoice-paid",
            InboxMessage::new("Invoice :number paid").title_param("number", self.number.as_str()),
        )
    }
}

// The application records that the examples read from.

#[derive(Debug, Default)]
pub struct Person {
    pub id: i64,
    pub name: String,
    pub avatar_url: String,
}

#[derive(Debug, Default)]
pub struct Invoice {
    pub id: i64,
    pub number: String,
    pub email: String,
    pub team_id: i64,
    pub customer: Person,
}

#[derive(Debug, Default)]
pub struct Team {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Default)]
pub struct Comment {
    pub author: Person,
    pub author_id: i64,
    pub author_name: String,
    pub author_avatar: Option<String>,
    pub excerpt: String,
    pub issue_id: i64,
    pub issue_number: i64,
    pub pull_request_id: i64,
    pub pull_request_number: i64,
}

#[derive(Debug, Default)]
pub struct Reply {
    pub author_name: String,
    pub discussion_id: i64,
    pub discussion_title: String,
    pub mentioned_user_ids: Vec<i64>,
}

#[derive(Debug, Default)]
pub struct Expense {
    pub id: i64,
    pub number: String,
}

#[derive(Debug, Default)]
pub struct Build {
    pub id: i64,
    pub number: String,
    pub duration: u64,
}

/// An export, import, post or message the example refers to by ID.
#[derive(Debug, Default)]
pub struct Record {
    pub id: i64,
}

#[derive(Debug, Default)]
pub struct Import {
    pub id: i64,
    pub processed: u32,
    pub total: u32,
}

#[derive(Debug)]
pub struct HistoricalNotification {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub body: Option<String>,
    pub url: Option<String>,
    pub created_at: jiff::Timestamp,
    pub read_at: Option<jiff::Timestamp>,
}

/// A chat integration that mirrors the recipient's pause.
#[derive(Debug)]
pub struct Chat;

impl Chat {
    pub fn set_paused_until(&self, _owner: &str, _until: Option<jiff::Timestamp>) {}
}

/// A newsletter integration that mirrors the product email preference.
#[derive(Debug)]
pub struct Newsletter;

impl Newsletter {
    pub fn set_subscribed(&self, _owner: &str, _subscribed: bool) {}
}

pub fn render_digest_template(_sections: &[(&str, Vec<&DigestItem>)]) -> String {
    String::new()
}

pub async fn test_center() -> Result<NotificationCenter, Box<dyn std::error::Error>> {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;
    let center = NotificationCenter::new(pool);
    center.migrate().await?;
    Ok(center)
}
