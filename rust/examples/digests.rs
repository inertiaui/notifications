//! Run once per minute with the same preference configuration as the host application.
//! `cargo run --example digests -- notifications.sqlite outbox.sqlite [--demo]`
use std::{error::Error, path::Path};

use inertiaui_notifications_core::{
    digest::{DigestBatch, DigestMailOptions, DigestMessage, DigestQueue},
    inbox::InboxScope,
    preferences::{
        Category, Frequency, PreferenceConfig, PreferenceStore, PreferenceUpdate, StoredPreferences,
    },
    store::InboxStore,
};
use jiff::{SignedDuration, Timestamp};
use serde_json::json;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use url::Url;
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

async fn open(path: &Path) -> Result<SqlitePool> {
    Ok(SqlitePoolOptions::new()
        .connect_with(
            SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(true),
        )
        .await?)
}

async fn migrate_outbox(pool: &SqlitePool) -> Result<()> {
    sqlx::raw_sql("CREATE TABLE IF NOT EXISTS digest_mail (
        id TEXT PRIMARY KEY NOT NULL, owner TEXT NOT NULL, subject TEXT NOT NULL, text_body TEXT NOT NULL,
        html_body TEXT NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
    );
    CREATE TABLE IF NOT EXISTS digest_mail_items (
        owner TEXT NOT NULL, channel TEXT NOT NULL, notification_id TEXT NOT NULL,
        mail_id TEXT NOT NULL REFERENCES digest_mail(id) DEFERRABLE INITIALLY DEFERRED,
        PRIMARY KEY(owner, channel, notification_id)
    );").execute(pool).await?;
    Ok(())
}

async fn spool(
    pool: &SqlitePool,
    cfg: &PreferenceConfig,
    prefs: &StoredPreferences,
    mut batch: DigestBatch,
    origin: &Url,
    now: Timestamp,
) -> Result<()> {
    if batch.channel != "mail" {
        return Err(format!("No delivery transport configured for {}", batch.channel).into());
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let mail_id = Uuid::new_v4().to_string();
    let mut fresh = Vec::new();
    for item in batch.items {
        let saved = sqlx::query(
            "INSERT INTO digest_mail_items(owner,channel,notification_id,mail_id)
            VALUES(?,?,?,?) ON CONFLICT(owner,channel,notification_id) DO NOTHING",
        )
        .bind(&batch.owner)
        .bind(&batch.channel)
        .bind(&item.id)
        .bind(&mail_id)
        .execute(&mut *tx)
        .await?;
        if saved.rows_affected() == 1 {
            fresh.push(item);
        }
    }
    if !fresh.is_empty() {
        batch.items = fresh;
        let scope = InboxScope::new(&batch.owner);
        let options = DigestMailOptions {
            app_name: "Example",
            origin,
            inbox_url: Some("/notifications"),
            preferences_url: Some("/settings/notifications"),
        };
        let mail = batch.mail(cfg, prefs, &scope, &options, now);
        sqlx::query(
            "INSERT INTO digest_mail(id,owner,subject,text_body,html_body) VALUES(?,?,?,?,?)",
        )
        .bind(&mail_id)
        .bind(&batch.owner)
        .bind(mail.subject)
        .bind(mail.text)
        .bind(mail.html)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn seed_demo(
    queue: &DigestQueue,
    preferences: &PreferenceStore,
    cfg: &PreferenceConfig,
    now: Timestamp,
) -> Result<()> {
    let owner = "digest-demo";
    let created = now.checked_sub(SignedDuration::from_hours(48))?;
    let update = PreferenceUpdate {
        frequencies: [("reports".to_owned(), Frequency::Daily)].into(),
        ..Default::default()
    };
    preferences.update(owner, cfg, update, created).await?;
    let message = DigestMessage {
        id: "weekly-report-ready".into(),
        kind: "ReportReady".into(),
        data: json!({"title":"Your report is ready","body":"Open the latest team report.","url":"/reports/latest"}),
        unless_read: false,
        in_inbox: false,
    };
    queue
        .route(owner, cfg, Some("reports"), "mail", Some(&message), created)
        .await?;
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let usage = "Usage: digests NOTIFICATIONS.sqlite OUTBOX.sqlite [--demo]";
    let source = args.next().ok_or(usage)?;
    let dest = args.next().ok_or(usage)?;
    let demo = match args.next() {
        None => false,
        Some(flag) if flag == "--demo" => true,
        _ => return Err(usage.into()),
    };
    if args.next().is_some() {
        return Err(usage.into());
    }

    let pool = open(Path::new(&source)).await?;
    let outbox = open(Path::new(&dest)).await?;
    let preferences = PreferenceStore::new(pool.clone());
    let inbox = InboxStore::new(pool.clone());
    let queue = DigestQueue::new(pool);
    preferences.migrate().await?;
    inbox.migrate().await?;
    migrate_outbox(&outbox).await?;
    let mut cfg = PreferenceConfig::default();
    cfg.categories.insert(
        "reports".into(),
        Category {
            label: Some("Reports".into()),
            digest: true,
            ..Default::default()
        },
    );
    let now = Timestamp::now();
    if demo {
        seed_demo(&queue, &preferences, &cfg, now).await?;
    }

    let origin = Url::parse("http://localhost")?;
    let report = queue
        .send_due(&cfg, &inbox, now, |batch| async {
            let prefs = preferences
                .get(&batch.owner)
                .await
                .map_err(|e| e.to_string())?;
            spool(&outbox, &cfg, &prefs, batch, &origin, now)
                .await
                .map_err(|e| e.to_string())
        })
        .await?;
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM digest_mail")
        .fetch_one(&outbox)
        .await?;
    println!(
        "{} recipient(s) processed, {total} email(s) in the outbox.",
        report.recipients_sent
    );
    for (owner, channel, error) in &report.failures {
        eprintln!("Delivery failed for {owner} on {channel}: {error}");
    }
    if !report.failures.is_empty() {
        return Err("Failed batches remain queued".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use inertiaui_notifications_core::digest::DigestItem;

    #[tokio::test]
    async fn repeated_or_partially_overlapping_batches_spool_each_item_once() -> Result<()> {
        let outbox = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await?;
        migrate_outbox(&outbox).await?;
        let cfg = PreferenceConfig::default();
        let prefs = StoredPreferences::default();
        let now = Timestamp::now();
        let origin = Url::parse("https://example.test/")?;
        for ids in [vec!["one", "two"], vec!["one", "two"], vec!["two", "three"]] {
            let items = ids
                .into_iter()
                .map(|id| DigestItem {
                    id: id.into(),
                    kind: "Report".into(),
                    category: "reports".into(),
                    channel: "mail".into(),
                    data: json!({"title":id}),
                    collapsed: None,
                    created_at: now,
                })
                .collect();
            let batch = DigestBatch {
                owner: "owner".into(),
                channel: "mail".into(),
                items,
            };
            spool(&outbox, &cfg, &prefs, batch, &origin, now).await?;
        }
        let subjects: Vec<String> =
            sqlx::query_scalar("SELECT subject FROM digest_mail ORDER BY rowid")
                .fetch_all(&outbox)
                .await?;
        assert_eq!(
            subjects,
            [
                "You have 2 new notifications",
                "You have 1 new notification"
            ]
        );
        let items: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM digest_mail_items")
            .fetch_one(&outbox)
            .await?;
        assert_eq!(items, 3);
        Ok(())
    }
}
