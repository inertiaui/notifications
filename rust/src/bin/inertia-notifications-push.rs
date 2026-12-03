//! CLI for administering the notification center's Web Push implementation.
use std::{env, error::Error, process::ExitCode, str::FromStr};

use inertiaui_notifications::{
    Pool, Recipient,
    push::{DeliveryResult, PushConfig, PushPayload, PushService, Vapid},
    store::InboxStore,
};
use jiff::Timestamp;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use url::Url;
use uuid::Uuid;

const HELP: &str = "\
inertia-notifications-push COMMAND

  vapid <subject>                  Print new VAPID environment assignments to stdout
  check-push                       Check credentials, app URL, tables and devices
  test-push <recipient-kind> <id>   Send a test notification to this account's devices
  drain [limit]                    Send up to 100 due notifications (or the given limit)

Use a mailto: or https:// contact for the VAPID subject. Save generated assignments
in the application's secret configuration. This command never edits an environment file.

For database commands export DATABASE_URL (sqlite://... or postgres://...), VAPID_PUBLIC_KEY,
VAPID_PRIVATE_KEY and VAPID_SUBJECT. Set APP_URL for check-push and test-push.
Optional PUSH_HOSTS (comma-separated), PUSH_TTL (seconds), and PUSH_ICON override defaults.
Run the application's migrations first. Schedule drain regularly to deliver queued pushes.";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn variable(key: &str) -> Result<String> {
    env::var(key)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("{key} must be set").into())
}

fn config() -> Result<PushConfig> {
    let mut config = PushConfig::new(
        &variable("VAPID_PUBLIC_KEY")?,
        &variable("VAPID_PRIVATE_KEY")?,
        &variable("VAPID_SUBJECT")?,
    )?;
    if let Ok(value) = env::var("PUSH_HOSTS") {
        config.hosts = value
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
    }
    if let Ok(value) = env::var("PUSH_TTL") {
        config.ttl = value
            .parse()
            .map_err(|_| "PUSH_TTL must be a nonnegative integer")?;
    }
    config.icon = env::var("PUSH_ICON").ok().filter(|s| !s.is_empty());
    Ok(config)
}

fn check_subject(subject: &str) -> Result<()> {
    if subject.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("The VAPID subject must not contain whitespace or control characters".into());
    }
    let url = Url::parse(subject)
        .map_err(|_| "Provide a mailto: address or HTTPS URL for the VAPID subject")?;
    let domain = match url.scheme() {
        "mailto" => url
            .path()
            .split_once('@')
            .filter(|(name, host)| !name.is_empty() && !host.is_empty() && !host.contains('@'))
            .map(|(_, host)| host),
        "https" => url.host_str(),
        _ => None,
    }
    .ok_or("Provide a mailto: address or HTTPS URL for the VAPID subject")?
    .to_ascii_lowercase();
    if ["localhost", "example.com", "example.org", "example.net"]
        .iter()
        .any(|d| domain == *d || domain.ends_with(&format!(".{d}")))
    {
        eprintln!(
            "Apple may reject VAPID subjects on a placeholder domain. Use the application's own domain."
        );
    }
    Ok(())
}

fn app_url() -> Result<Url> {
    let url = Url::parse(&variable("APP_URL")?).map_err(|_| "APP_URL must be an absolute URL")?;
    let loopback = match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain(host)) => host == "localhost" || host.ends_with(".localhost"),
        None => false,
    };
    if url.scheme() != "https" && !(url.scheme() == "http" && loopback)
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Web Push requires an HTTPS APP_URL or a loopback URL".into());
    }
    Ok(url)
}

fn report(results: &[DeliveryResult]) -> Result<()> {
    for result in results {
        let status = result
            .status
            .map(|code| code.to_string())
            .unwrap_or_else(|| "skipped".into());
        let reason = result
            .reason
            .as_deref()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>();
        println!("Device {}  {status} {reason}", result.device_id);
    }
    let accepted = results.iter().filter(|r| r.delivered()).count();
    println!("{accepted}/{} devices accepted a push.", results.len());
    if accepted == results.len() {
        Ok(())
    } else {
        Err("One or more pushes were not accepted".into())
    }
}

async fn run(args: &[String]) -> Result<()> {
    match args {
        [] => {
            println!("{HELP}");
            return Ok(());
        }
        [flag] if flag == "--help" || flag == "-h" => {
            println!("{HELP}");
            return Ok(());
        }
        [cmd, subject] if cmd == "vapid" => {
            check_subject(subject)?;
            // Keep a pasted assignment literal, even for contact URLs containing a shell metacharacter.
            let subject = if subject
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b":@./+_-".contains(&c))
            {
                subject.clone()
            } else {
                format!("'{}'", subject.replace('\'', "'\\''"))
            };
            let (public, private) = Vapid::generate_keys()?;
            println!(
                "VAPID_PUBLIC_KEY={public}\nVAPID_PRIVATE_KEY={private}\nVAPID_SUBJECT={subject}"
            );
            return Ok(());
        }
        [cmd] if cmd == "check-push" || cmd == "drain" => {}
        [cmd, _] if cmd == "drain" => {}
        [cmd, _, _] if cmd == "test-push" => {}
        _ => return Err(format!("Invalid arguments.\n\n{HELP}").into()),
    }
    let command = &args[0];
    let cfg = config()?;
    let pool = connect(&variable("DATABASE_URL")?, command == "check-push").await?;
    let service = PushService::new(pool.clone(), cfg)?;
    match command.as_str() {
        "check-push" => {
            check_subject(&variable("VAPID_SUBJECT")?)?;
            let origin = app_url()?;
            let (total, rotated, expired, queued) = service.diagnostics().await?;
            println!(
                "VAPID keys and subject are valid.\nApplication origin {}\nDevices {total} ({rotated} on an older key, {expired} expired)\nQueued pushes {queued}",
                origin.origin().ascii_serialization()
            );
            Ok(())
        }
        "test-push" => {
            let owner = Recipient::new(&args[1], &args[2]).owner();
            let origin = app_url()?;
            let mut payload = PushPayload::new(
                Uuid::new_v4().to_string(),
                format!(
                    "Test push from {}",
                    origin.host_str().unwrap_or("the application")
                ),
                origin.as_str(),
            );
            payload.body = Some("Pushes reach this device. Click to open the application.".into());
            payload.icon = service.config().icon.clone();
            payload.timestamp = Some(Timestamp::now().as_millisecond());
            let results = service.send(&owner, &payload).await?;
            if results.is_empty() {
                return Err("This recipient has no subscribed devices".into());
            }
            report(&results)
        }
        "drain" => {
            let limit = args
                .get(1)
                .map(|s| s.parse::<u32>())
                .transpose()
                .map_err(|_| "The drain limit must be a nonnegative integer")?
                .unwrap_or(100);
            let results = service.deliver_due(&InboxStore::new(pool), limit).await?;
            report(&results)
        }
        _ => unreachable!(),
    }
}

async fn connect(url: &str, read_only: bool) -> Result<Pool> {
    #[cfg(feature = "database-postgres")]
    if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        let options = sqlx::postgres::PgConnectOptions::from_str(url)
            .map_err(|_| "DATABASE_URL must be a valid PostgreSQL URL")?;
        let options = if read_only {
            options.options([("default_transaction_read_only", "on")])
        } else {
            options
        };
        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect_with(options)
            .await?;
        return Ok(pool.into());
    }
    let options = SqliteConnectOptions::from_str(url)
        .map_err(|_| "DATABASE_URL must be a valid SQLite URL")?
        .create_if_missing(false)
        .read_only(read_only);
    let pool = SqlitePoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await?;
    Ok(pool.into())
}

fn main() -> ExitCode {
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(Box::<dyn Error>::from)
        .and_then(|rt| rt.block_on(run(&env::args().skip(1).collect::<Vec<_>>())));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
