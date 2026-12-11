use std::process::ExitCode;

use inertiaui_notifications::CenterConfig;
use inertiaui_notifications::preferences::Category;
use inertiaui_notifications::{
    Inbox, InboxDelivery, InboxMessage, InboxPage, InboxRoute, Notifications, PushDevice, Toast,
    authorize_inbox, middleware,
};
use laravel::auth::{Auth, Authenticatable, Authenticated, RememberToken};
use laravel::config::database::ConnectionConfig;
use laravel::foundation::ApplicationBuilder;
use laravel::hash::{Password, PasswordHash};
use laravel::http::{Redirect, Response, StatusCode};
use laravel::inertia::{self, RootPage};
use laravel::model::{self, Model, create, model};
use laravel::notification::{self, Receives};
use laravel::time::Timestamp;
use laravel::validation::Valid;
use laravel::view::Html;
use laravel::{Application, db};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Receives<Inbox> for User {
    fn route(&self) -> Option<InboxRoute> {
        Some(InboxRoute::for_model(self))
    }
}

struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    fn root_view(&self, page: &RootPage<'_>) -> laravel::Result<Html> {
        Ok(Html::raw(format!(
            r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">{}<link rel="stylesheet" href="/build/app.css"><script type="module" src="/build/app.js"></script></head><body>{}</body></html>"#,
            page.head(),
            page.body()
        )))
    }
}

#[laravel::input]
#[validate(anyone)]
struct Credentials {
    #[validate(required, email)]
    email: String,
    #[validate(required, password(min = 8))]
    password: Password,
}

async fn register(Valid(form): Valid<Credentials>) -> laravel::Result<StatusCode> {
    create!(User {
        email: &form.email,
        password: &form.password
    })
    .await?;
    Ok(StatusCode::CREATED)
}

async fn login(
    auth: Auth<User>,
    device: PushDevice,
    Valid(form): Valid<Credentials>,
) -> laravel::Result<Response> {
    let user = auth.attempt(&form.email, &form.password).await?;
    device.after_login(&user, StatusCode::NO_CONTENT).await
}

async fn logout(auth: Auth<User>, device: PushDevice) -> laravel::Result<Response> {
    auth.logout().await?;
    device.after_logout(StatusCode::NO_CONTENT).await
}

struct DemoNotification;

#[laravel::notification]
impl DemoNotification {
    #[via(Inbox)]
    fn inbox(&self, _: &User) -> InboxDelivery {
        InboxDelivery::new(
            "demo",
            InboxMessage::new("Your Laravel notification arrived")
                .category("updates")
                .toast("success"),
        )
    }
}

async fn notify(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    notification::to(&user).send(DemoNotification).await?;
    Ok(Redirect::to("/notifications"))
}

/// Flash a toast, then redirect, so the next full page load shows it.
async fn toast() -> laravel::Result<Redirect> {
    Toast::success("Welcome back").flash()?;
    Ok(Redirect::to("/"))
}

async fn notifications(inbox: InboxPage<User>) -> inertia::Page {
    inertia::render("Notifications", inbox)
}

db::migrations!(fn migrations = "database/migrations");

fn configure(provider: Notifications<User>) -> ApplicationBuilder {
    Application::configure()
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .with_config(|config, env| {
            config.database.default = "sqlite".into();
            config
                .database
                .add_connection(
                    "sqlite",
                    ConnectionConfig::new("sqlite://notifications-demo.sqlite?mode=rwc"),
                )
                .apply_env(env);
            let center = config.section_mut::<CenterConfig>();
            if let Some(origin) = env.get("APP_URL") {
                center.origin = origin;
            }
            center.broadcast_notifications = true;
            center.broadcast_changes = true;
            center.preferences.categories.insert(
                "updates".into(),
                Category {
                    label: Some("Updates".into()),
                    channels: Some(vec!["inbox".into()]),
                    ..Category::default()
                },
            );
        })
        .with_migrations(migrations())
        .with_schedule(|schedule, _| {
            schedule
                .command("inertia-notifications:unsnooze")
                .every_minute();
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            routing
                .web(|routes| {
                    routes.inertia("/", "Home");
                    routes.post("/register", register);
                    routes.post("/login", login);
                    routes.post("/logout", logout);
                    routes.post("/notify", notify);
                    routes.get("/toast", toast);
                    routes.get("/notifications", notifications);
                })
                .channels(|channels| {
                    channels.private(
                        &format!("{}.{{id}}", User::META.morph),
                        authorize_inbox::<User>,
                    );
                });
        })
        .with_middleware(|stack, _| {
            stack.web(|web| {
                web.append(middleware::<User>(HandleInertiaRequests));
            });
        })
}

fn main() -> ExitCode {
    configure(Notifications::default()).run()
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod push_device_tests;
