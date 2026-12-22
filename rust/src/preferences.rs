use std::collections::BTreeMap;
use std::sync::Arc;

use indexmap::IndexMap;
use jiff::{Timestamp, civil::Time, tz::TimeZone};
use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::digest;

pub(crate) const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

/// An error from validating, reading or saving preferences and held digest items.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PreferenceError {
    /// A setting or update failed validation.
    #[error("{field}: {message}")]
    Invalid {
        /// The path of the invalid input, such as `notificationHours.days.monday.0`.
        field: String,
        /// What is wrong with the input, such as `Unknown timezone`.
        message: String,
    },
    /// A database query failed.
    #[error("{0}")]
    Database(laravel::Error),
    /// Saved settings or message data could not be converted to or from JSON.
    #[error(transparent)]
    StoredData(#[from] serde_json::Error),
    /// A date, time or timezone calculation failed.
    #[error(transparent)]
    Calendar(#[from] jiff::Error),
}

impl From<laravel::Error> for PreferenceError {
    fn from(error: laravel::Error) -> Self {
        Self::Database(error)
    }
}

impl PreferenceError {
    pub(crate) fn invalid(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Invalid {
            field: field.into(),
            message: message.into(),
        }
    }
}

/// How often a recipient receives a category on the channels that digests hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Frequency {
    /// Send each notification right away. Always offered, and the default.
    #[default]
    Instant,
    /// Send a digest at the start of each hour in the recipient's timezone.
    Hourly,
    /// Send a digest each day at `digest_time` in the recipient's timezone.
    Daily,
    /// Send a digest each week on `digest_weekday` at `digest_time`.
    Weekly,
}

/// A preference channel, shown as a column of switches on the settings page.
#[derive(Clone, Debug)]
pub struct Channel {
    /// The name shown above the column, translated for the recipient.
    pub label: String,
    /// The delivery channel names that the switch controls, such as `inbox` and `broadcast`.
    pub via: Vec<String>,
    /// Whether users may turn the channel off for every category at once. Defaults to `true`.
    pub global_switch: bool,
}

impl Channel {
    /// Create a channel that controls the given delivery channel names, with its global switch on.
    pub fn new(label: impl Into<String>, via: &[&str]) -> Self {
        Self {
            label: label.into(),
            via: via.iter().map(|s| s.to_string()).collect(),
            global_switch: true,
        }
    }
}

/// A notification category, shown as a row of switches on the settings page.
#[derive(Clone, Default, Debug)]
pub struct Category {
    /// The name of the category, translated for the recipient. `None` shows the key.
    pub label: Option<String>,
    /// Text shown below the label, translated for the recipient.
    pub description: Option<String>,
    /// The key of the group that the category shows in.
    pub group: Option<String>,
    /// Whether the category always sends, such as security alerts. Its switches show as on and disabled.
    pub locked: bool,
    /// Whether the category stays off until the user turns it on.
    pub opt_in: bool,
    /// Whether users may receive the category in an hourly, daily or weekly digest.
    pub digest: bool,
    /// None offers all configured channels. An empty list offers none.
    pub channels: Option<Vec<String>>,
}

/// A heading that collects related categories on the settings page.
#[derive(Clone, Default, Debug)]
pub struct Group {
    /// The heading, translated for the recipient. `None` shows the group key.
    pub label: Option<String>,
    /// Text shown below the heading, translated for the recipient.
    pub description: Option<String>,
}

/// Look up a recipient's timezone by owner key. `None` falls back to the saved browser timezone.
pub type TimezoneResolver = Arc<dyn Fn(&str) -> Option<TimeZone> + Send + Sync>;

/// The preference, digest, notification hours and pause settings of a notification center.
#[derive(Clone)]
pub struct PreferenceConfig {
    /// The preference channels by key, in display order. Defaults to `inbox` and `mail`.
    pub channels: IndexMap<String, Channel>,
    /// The categories by key, in display order. The key `*` is reserved.
    pub categories: IndexMap<String, Category>,
    /// The category groups by key, in display order.
    pub groups: IndexMap<String, Group>,
    /// The preference channel keys that digests, notification hours and pauses hold. Defaults to `mail`.
    pub digest_channels: Vec<String>,
    /// The digest frequencies users may choose besides instant. Defaults to hourly, daily and weekly.
    pub frequencies: Vec<Frequency>,
    /// The local time at which daily and weekly digests go out. Defaults to 08:00.
    pub digest_time: Time,
    /// The day on which weekly digests go out. Defaults to Monday.
    pub digest_weekday: jiff::civil::Weekday,
    /// The timezone of recipients without a resolved or saved timezone. Defaults to UTC.
    pub timezone: TimeZone,
    /// Look up a recipient's timezone, taking precedence over the saved browser timezone.
    pub resolve_timezone: Option<TimezoneResolver>,
    /// Whether users may choose notification hours. Defaults to `false`.
    pub notification_hours_enabled: bool,
    /// The initial notification hours by lowercase weekday, as ranges such as `09:00-17:00`.
    /// A day that is not listed defaults to `07:00-22:00`.
    pub days: BTreeMap<String, Vec<String>>,
    /// Whether users may pause their notifications. Defaults to `false`.
    pub pause_enabled: bool,
    /// The pause menu entries, as minutes or `"tomorrow"`. Defaults to 30, 60, 120 and `"tomorrow"`.
    pub pause_presets: Vec<Value>,
    /// Whether web push is enabled, which adds a `push` channel unless a configured channel covers it.
    /// `NotificationCenter::with_push` sets it.
    pub push_enabled: bool,
}

impl std::fmt::Debug for PreferenceConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreferenceConfig")
            .field("channels", &self.channels)
            .field("categories", &self.categories)
            .field("groups", &self.groups)
            .field("digest_channels", &self.digest_channels)
            .field("frequencies", &self.frequencies)
            .field("digest_time", &self.digest_time)
            .field("digest_weekday", &self.digest_weekday)
            .field("timezone", &self.timezone)
            .field("resolve_timezone", &self.resolve_timezone.is_some())
            .field(
                "notification_hours_enabled",
                &self.notification_hours_enabled,
            )
            .field("days", &self.days)
            .field("pause_enabled", &self.pause_enabled)
            .field("pause_presets", &self.pause_presets)
            .field("push_enabled", &self.push_enabled)
            .finish()
    }
}

impl Default for PreferenceConfig {
    fn default() -> Self {
        Self {
            channels: IndexMap::from([
                (
                    "inbox".into(),
                    Channel::new("In the app", &["inbox", "database", "broadcast"]),
                ),
                ("mail".into(), Channel::new("Email", &["mail"])),
            ]),
            categories: IndexMap::new(),
            groups: IndexMap::new(),
            digest_channels: vec!["mail".into()],
            frequencies: vec![Frequency::Hourly, Frequency::Daily, Frequency::Weekly],
            digest_time: Time::constant(8, 0, 0, 0),
            digest_weekday: jiff::civil::Weekday::Monday,
            timezone: TimeZone::UTC,
            resolve_timezone: None,
            notification_hours_enabled: false,
            days: BTreeMap::new(),
            pause_enabled: false,
            pause_presets: vec![json!(30), json!(60), json!(120), json!("tomorrow")],
            push_enabled: false,
        }
    }
}

impl PreferenceConfig {
    /// Check the initial notification hours. Return [`PreferenceError::Invalid`] for a key that is
    /// not a lowercase weekday or a range that is not `HH:MM-HH:MM`.
    pub fn validate(&self) -> Result<(), PreferenceError> {
        for (day, ranges) in &self.days {
            if !DAYS.contains(&day.as_str()) || ranges.iter().any(|r| time_range(r).is_none()) {
                return Err(PreferenceError::invalid(
                    format!("notification_hours.days.{day}"),
                    "Expected a weekday and ranges such as 09:00-17:00",
                ));
            }
        }
        Ok(())
    }

    /// Return the pause menu entries as positive minute counts and `"tomorrow"`, dropping invalid
    /// entries and duplicates. Numeric strings such as `"90"` become numbers.
    pub fn pause_presets(&self) -> Vec<Value> {
        let mut presets = Vec::new();
        for entry in &self.pause_presets {
            let preset = if entry.as_str() == Some("tomorrow") {
                Some(entry.clone())
            } else {
                entry
                    .as_i64()
                    .or_else(|| entry.as_str()?.parse().ok())
                    .filter(|m| *m > 0)
                    .map(Value::from)
            };
            if let Some(value) = preset
                && !presets.contains(&value)
            {
                presets.push(value);
            }
        }
        presets
    }

    fn needs_push(&self) -> bool {
        self.push_enabled
            && !self.channels.contains_key("push")
            && !self
                .channels
                .iter()
                .any(|(key, c)| key != "*" && c.via.iter().any(|via| via == "push"))
    }

    fn offered(&self) -> Vec<(&str, Channel)> {
        let mut channels: Vec<_> = self
            .channels
            .iter()
            .filter(|(k, _)| k.as_str() != "*")
            .map(|(k, v)| (k.as_str(), v.clone()))
            .collect();
        if self.needs_push() {
            channels.push(("push", Channel::new("Push", &["push"])));
        }
        channels
    }

    fn channel_for(&self, via: &str) -> Option<&str> {
        self.channels
            .iter()
            .find(|(k, c)| k.as_str() != "*" && c.via.iter().any(|x| x == via))
            .map(|(k, _)| k.as_str())
            .or_else(|| (via == "push" && self.needs_push()).then_some("push"))
    }

    /// Return the configured category for a key, or `None` for no key, `*` or an unlisted key.
    pub fn category(&self, key: Option<&str>) -> Option<&Category> {
        key.filter(|k| *k != "*")
            .and_then(|k| self.categories.get(k))
    }

    fn has_channel(&self, category: &Category, channel: &str) -> bool {
        channel != "*"
            && (self.channels.contains_key(channel) || (channel == "push" && self.needs_push()))
            && category
                .channels
                .as_ref()
                .is_none_or(|channels| channels.iter().any(|c| c == channel))
    }

    pub(crate) fn holds_channel(&self, category: &Category, via: &str) -> bool {
        !matches!(via, "inbox" | "push")
            && self.channel_for(via).is_some_and(|channel| {
                self.has_channel(category, channel)
                    && self.digest_channels.iter().any(|c| c == channel)
            })
    }

    fn offers_digest(&self, category: &Category) -> bool {
        category.digest
            && !category.locked
            && self
                .digest_channels
                .iter()
                .any(|c| self.has_channel(category, c))
    }

    fn offered_frequencies(&self) -> Vec<Frequency> {
        [
            Frequency::Instant,
            Frequency::Hourly,
            Frequency::Daily,
            Frequency::Weekly,
        ]
        .into_iter()
        .filter(|f| *f == Frequency::Instant || self.frequencies.contains(f))
        .collect()
    }
}

/// A recipient's notification hours: the times of each weekday when held channels may reach them.
#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NotificationHours {
    /// Whether the recipient turned notification hours on.
    pub enabled: bool,
    /// Ranges such as `09:00-17:00` by lowercase weekday. A range that ends at or before its
    /// start runs past midnight.
    pub days: BTreeMap<String, Vec<String>>,
}

pub(crate) fn clock(text: &str) -> Option<Time> {
    let b = text.as_bytes();
    if b.len() != 5 || b[2] != b':' || ![b[0], b[1], b[3], b[4]].iter().all(u8::is_ascii_digit) {
        return None;
    }
    Time::new(
        ((b[0] - b'0') * 10 + b[1] - b'0') as i8,
        ((b[3] - b'0') * 10 + b[4] - b'0') as i8,
        0,
        0,
    )
    .ok()
}

fn time_range(range: &str) -> Option<(Time, Time)> {
    let (a, b) = range.split_once('-')?;
    Some((clock(a)?, clock(b)?))
}

impl NotificationHours {
    fn has_ranges(&self) -> bool {
        self.days.values().any(|r| !r.is_empty())
    }

    fn ranges(&self, weekday: usize) -> impl Iterator<Item = (Time, Time)> + '_ {
        self.days
            .get(DAYS[weekday])
            .into_iter()
            .flatten()
            .filter_map(|s| time_range(s))
    }

    fn includes(&self, at: Timestamp, tz: &TimeZone) -> bool {
        let local = tz.to_datetime(at);
        let day = local.date().weekday().to_monday_zero_offset() as usize;
        let time = local.time();
        self.ranges(day)
            .any(|(start, end)| time >= start && (end <= start || time < end))
            || self
                .ranges((day + 6) % 7)
                .any(|(start, end)| end <= start && time < end)
    }

    fn next_start(&self, at: Timestamp, tz: &TimeZone) -> Result<Timestamp, PreferenceError> {
        let mut date = tz.to_datetime(at).date();
        for _ in 0..8 {
            let mut first: Option<Timestamp> = None;
            for (start, _) in self.ranges(date.weekday().to_monday_zero_offset() as usize) {
                let ts = tz.to_timestamp(date.to_datetime(start))?;
                if ts > at {
                    first = Some(first.map_or(ts, |prev| prev.min(ts)));
                }
            }
            if let Some(first) = first {
                return Ok(first);
            }
            date = date.tomorrow()?;
        }
        Ok(at)
    }
}

/// A change to a recipient's notification hours.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HoursUpdate {
    /// Turn notification hours on or off. `None` keeps the current setting.
    pub enabled: Option<bool>,
    /// New ranges such as `09:00-17:00` by lowercase weekday. Days not listed keep their ranges.
    pub days: BTreeMap<String, Vec<String>>,
}

/// A change to a recipient's preferences, in the camel case shape that the settings component sends.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PreferenceUpdate {
    /// Switches by category key, then preference channel key. Locked and unlisted categories,
    /// and channels that a category does not offer, are ignored.
    pub preferences: BTreeMap<String, BTreeMap<String, bool>>,
    /// Global switches by preference channel key. Channels without a global switch are ignored.
    pub channels: BTreeMap<String, bool>,
    /// Digest frequencies by category key. A frequency that is not offered is an error.
    pub frequencies: BTreeMap<String, Frequency>,
    /// The recipient's IANA timezone name, such as `Europe/Amsterdam`.
    pub timezone: Option<String>,
    /// Changes to the recipient's notification hours. Unknown days and malformed ranges are
    /// errors. While the application does not offer notification hours, a valid change is
    /// ignored, as in the PHP package.
    pub notification_hours: Option<HoursUpdate>,
}

impl PreferenceUpdate {
    /// Set a channel switch for one category using its configured preference channel key.
    #[must_use]
    pub fn category_channel(
        mut self,
        category: impl Into<String>,
        channel: impl Into<String>,
        enabled: bool,
    ) -> Self {
        self.preferences
            .entry(category.into())
            .or_default()
            .insert(channel.into(), enabled);
        self
    }

    /// Set a channel switch across all categories.
    #[must_use]
    pub fn global_channel(mut self, channel: impl Into<String>, enabled: bool) -> Self {
        self.channels.insert(channel.into(), enabled);
        self
    }

    /// Return whether the update holds a switch, a frequency or a notification hours change.
    /// A timezone alone does not count.
    pub fn has_choices(&self) -> bool {
        !self.preferences.is_empty()
            || !self.channels.is_empty()
            || !self.frequencies.is_empty()
            || self
                .notification_hours
                .as_ref()
                .is_some_and(|h| h.enabled.is_some() || !h.days.is_empty())
    }
}

/// A recipient's saved switches, frequencies, timezone, notification hours and pause.
/// Each method reads them against a [`PreferenceConfig`].
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredPreferences {
    #[serde(skip)]
    owner: String,
    choices: BTreeMap<String, BTreeMap<String, bool>>,
    switches: BTreeMap<String, bool>,
    frequencies: BTreeMap<String, Frequency>,
    timezone: Option<String>,
    hours: Option<NotificationHours>,
    paused_until: Option<Timestamp>,
}

impl StoredPreferences {
    /// Return the recipient's timezone: the resolver's result, then the saved browser timezone,
    /// then the configured default.
    pub fn timezone(&self, cfg: &PreferenceConfig) -> TimeZone {
        cfg.resolve_timezone
            .as_ref()
            .and_then(|f| f(&self.owner))
            .or_else(|| self.timezone.as_deref().and_then(|s| TimeZone::get(s).ok()))
            .unwrap_or_else(|| cfg.timezone.clone())
    }

    fn channel_enabled(&self, cfg: &PreferenceConfig, channel: &str) -> bool {
        let switchable = cfg
            .channels
            .get(channel)
            .is_some_and(|option| channel != "*" && option.global_switch)
            || (channel == "push" && cfg.needs_push());
        !switchable || self.switches.get(channel).copied().unwrap_or(true)
    }

    fn choice(&self, cfg: &PreferenceConfig, category: &str, channel: &str) -> bool {
        let Some(cat) = cfg.category(Some(category)) else {
            return true;
        };
        cat.locked
            || self
                .choices
                .get(category)
                .and_then(|c| c.get(channel))
                .copied()
                .unwrap_or(!cat.opt_in)
    }

    /// Return whether a notification of `category` may go out on the delivery channel `via`, such
    /// as `mail`. Missing, unlisted and locked categories, and channels that no preference channel
    /// covers, are always allowed.
    pub fn allows(&self, cfg: &PreferenceConfig, category: Option<&str>, via: &str) -> bool {
        let Some((key, cat)) =
            category.and_then(|key| cfg.category(Some(key)).map(|cat| (key, cat)))
        else {
            return true;
        };
        let Some(channel) = cfg.channel_for(via) else {
            return true;
        };
        cat.locked
            || !cfg.has_channel(cat, channel)
            || self.channel_enabled(cfg, channel) && self.choice(cfg, key, channel)
    }

    /// Return the recipient's digest frequency for a category. A category without a digest, or a
    /// saved frequency that is no longer offered, returns [`Frequency::Instant`].
    pub fn frequency(&self, cfg: &PreferenceConfig, category: &str) -> Frequency {
        if !cfg
            .category(Some(category))
            .is_some_and(|c| cfg.offers_digest(c))
        {
            return Frequency::Instant;
        }
        self.frequencies
            .get(category)
            .copied()
            .filter(|f| cfg.frequencies.contains(f))
            .unwrap_or_default()
    }

    /// Return the recipient's notification hours. Days they never changed use the configured
    /// `days`, or `07:00-22:00`.
    pub fn notification_hours(&self, cfg: &PreferenceConfig) -> NotificationHours {
        let saved = self.hours.as_ref();
        NotificationHours {
            enabled: saved.is_some_and(|s| s.enabled),
            days: DAYS
                .iter()
                .map(|day| {
                    (
                        day.to_string(),
                        saved
                            .and_then(|s| s.days.get(*day))
                            .or_else(|| cfg.days.get(*day))
                            .cloned()
                            .unwrap_or_else(|| vec!["07:00-22:00".into()]),
                    )
                })
                .collect(),
        }
    }

    /// Return the end of the pause that is active at `at`. `None` when there is none or pausing
    /// is disabled.
    pub fn paused_until(&self, cfg: &PreferenceConfig, at: Timestamp) -> Option<Timestamp> {
        self.paused_until
            .filter(|until| cfg.pause_enabled && *until > at)
    }

    /// Return whether `at` falls within the recipient's notification hours. Always `true` when
    /// the configuration or the recipient has notification hours off.
    pub fn within_notification_hours(&self, cfg: &PreferenceConfig, at: Timestamp) -> bool {
        if !cfg.notification_hours_enabled {
            return true;
        }
        let hours = self.notification_hours(cfg);
        !hours.enabled || !hours.has_ranges() || hours.includes(at, &self.timezone(cfg))
    }

    /// Return whether a notification of `category` arrives quietly at `at`, during a pause or
    /// outside notification hours. Missing, unlisted and locked categories are never silenced.
    pub fn silences(&self, cfg: &PreferenceConfig, category: Option<&str>, at: Timestamp) -> bool {
        cfg.category(category).is_some_and(|c| !c.locked)
            && (self.paused_until(cfg, at).is_some() || !self.within_notification_hours(cfg, at))
    }

    /// Return the earliest time from `at` when held channels may reach the recipient: after an
    /// active pause and within notification hours.
    pub fn delivery_time(
        &self,
        cfg: &PreferenceConfig,
        at: Timestamp,
    ) -> Result<Timestamp, PreferenceError> {
        let after_pause = self.paused_until(cfg, at).unwrap_or(at);
        if self.within_notification_hours(cfg, after_pause) {
            return Ok(after_pause);
        }
        self.notification_hours(cfg)
            .next_start(after_pause, &self.timezone(cfg))
    }

    /// Return the settings component's response, with labels and descriptions untranslated.
    pub fn listing(&self, cfg: &PreferenceConfig) -> Value {
        self.listing_with(cfg, str::to_owned)
    }

    /// Return the settings component's response, passing labels and descriptions through `translate`.
    pub fn listing_with(
        &self,
        cfg: &PreferenceConfig,
        translate: impl Fn(&str) -> String,
    ) -> Value {
        self.listing_categories(cfg, cfg.categories.iter(), translate)
    }

    fn listing_categories<'a>(
        &self,
        cfg: &PreferenceConfig,
        categories: impl IntoIterator<Item = (&'a String, &'a Category)>,
        translate: impl Fn(&str) -> String,
    ) -> Value {
        let offered = cfg.offered();
        let channels: Vec<_> = offered.iter().map(|(key,c)| json!({
            "key":key, "label":translate(&c.label), "globalSwitch":c.global_switch,
            "enabled":self.channel_enabled(cfg,key),"digest":cfg.digest_channels.iter().any(|v|v == key),
            "inbox":c.via.iter().any(|v|v == "inbox"),"push":c.via.iter().any(|v|v == "push")
        })).collect();
        let mut groups = cfg.groups.clone();
        let mut rows = vec![];
        let mut used_groups = std::collections::BTreeSet::new();
        for (key, cat) in categories.into_iter().filter(|(k, _)| k.as_str() != "*") {
            if let Some(g) = &cat.group {
                used_groups.insert(g);
                groups.entry(g.clone()).or_default();
            }
            let choices: IndexMap<_, _> = offered
                .iter()
                .filter(|(c, _)| cfg.has_channel(cat, c))
                .map(|(channel, _)| (channel, self.choice(cfg, key, channel)))
                .collect();
            rows.push(json!({"key":key,"label":translate(cat.label.as_deref().unwrap_or(key)),
                "description":cat.description.as_deref().map(&translate),"group":cat.group,"locked":cat.locked,
                "channels":choices,"frequency":cfg.offers_digest(cat).then(|| self.frequency(cfg,key))}));
        }
        let groups:Vec<_> = groups.into_iter().filter(|(k,_)| used_groups.contains(k)).map(|(key,g)| json!({
            "key":key,"label":translate(g.label.as_deref().unwrap_or(&key)),"description":g.description.as_deref().map(&translate)
        })).collect();
        json!({"channels":channels, "groups":groups,"categories":rows,
            "frequencies":cfg.offered_frequencies(),"notificationHours":cfg.notification_hours_enabled.then(|| self.notification_hours(cfg))})
    }

    fn apply(
        &mut self,
        cfg: &PreferenceConfig,
        update: PreferenceUpdate,
    ) -> Result<(), PreferenceError> {
        if let Some(tz) = update.timezone {
            TimeZone::get(&tz)
                .map_err(|_| PreferenceError::invalid("timezone", "Unknown timezone"))?;
            self.timezone = Some(tz);
        }
        for (key, f) in update.frequencies {
            if !cfg.offered_frequencies().contains(&f) {
                return Err(PreferenceError::invalid(
                    format!("frequencies.{key}"),
                    "Frequency is not offered",
                ));
            }
            if cfg
                .category(Some(&key))
                .is_some_and(|c| cfg.offers_digest(c))
            {
                self.frequencies.insert(key, f);
            }
        }
        for (key, enabled) in update.channels {
            if cfg
                .offered()
                .iter()
                .any(|(k, c)| *k == key && c.global_switch)
            {
                self.switches.insert(key, enabled);
            }
        }
        for (key, values) in update.preferences {
            if let Some(cat) = cfg.category(Some(&key)).filter(|c| !c.locked) {
                let choices = self.choices.entry(key).or_default();
                choices.extend(values.into_iter().filter(|(k, _)| cfg.has_channel(cat, k)));
            }
        }
        if let Some(change) = update.notification_hours {
            let mut hours = self.notification_hours(cfg);
            let current = hours.clone();
            if let Some(enabled) = change.enabled {
                hours.enabled = enabled;
            }
            for (day, mut ranges) in change.days {
                if !DAYS.contains(&day.as_str()) {
                    return Err(PreferenceError::invalid(
                        "notificationHours.days",
                        "Unknown weekday",
                    ));
                }
                for (i, s) in ranges.iter().enumerate() {
                    if time_range(s).is_none() {
                        return Err(PreferenceError::invalid(
                            format!("notificationHours.days.{day}.{i}"),
                            "Expected HH:MM-HH:MM",
                        ));
                    }
                }
                ranges.sort();
                hours.days.insert(day, ranges);
            }
            if cfg.notification_hours_enabled {
                if !hours.has_ranges() {
                    return Err(PreferenceError::invalid(
                        "notificationHours.days",
                        "At least one day must have a range",
                    ));
                }
                if current != hours {
                    self.hours = Some(hours);
                }
            }
        }
        Ok(())
    }
}

/// Effective changes are reported after the storage transaction commits.
#[derive(Clone, Debug)]
pub enum PreferenceEvent {
    /// The recipient changed switches, frequencies or notification hours. Each map holds only the
    /// changed values.
    Changed {
        /// The recipient's owner key, as returned by `Recipient::owner()`.
        owner: String,
        /// The new switches by category key, then preference channel key.
        categories: BTreeMap<String, BTreeMap<String, bool>>,
        /// The new global switches by preference channel key.
        channels: BTreeMap<String, bool>,
        /// The new digest frequencies by category key.
        frequencies: BTreeMap<String, Frequency>,
        /// The new notification hours, or `None` when they did not change.
        hours: Option<NotificationHours>,
    },
    /// The recipient paused their notifications or changed the end of the pause.
    Paused {
        /// The recipient's owner key, as returned by `Recipient::owner()`.
        owner: String,
        /// The end of the pause.
        until: Timestamp,
    },
    /// The recipient ended an active pause early.
    Resumed {
        /// The recipient's owner key, as returned by `Recipient::owner()`.
        owner: String,
    },
}

fn change_event(
    owner: &str,
    cfg: &PreferenceConfig,
    before: &StoredPreferences,
    after: &StoredPreferences,
    now: Timestamp,
) -> Option<PreferenceEvent> {
    if before.paused_until != after.paused_until {
        if let Some(until) = after.paused_until {
            return Some(PreferenceEvent::Paused {
                owner: owner.to_owned(),
                until,
            });
        }
        if before.paused_until.is_some_and(|until| until > now) {
            return Some(PreferenceEvent::Resumed {
                owner: owner.to_owned(),
            });
        }
    }
    let channels: BTreeMap<_, _> = after
        .switches
        .iter()
        .filter(|(k, _)| before.channel_enabled(cfg, k) != after.channel_enabled(cfg, k))
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    let categories: BTreeMap<_, _> = after
        .choices
        .iter()
        .filter_map(|(category, choices)| {
            let changed: BTreeMap<_, _> = choices
                .iter()
                .filter(|(ch, _)| {
                    before.choice(cfg, category, ch) != after.choice(cfg, category, ch)
                })
                .map(|(k, v)| (k.clone(), *v))
                .collect();
            (!changed.is_empty()).then(|| (category.clone(), changed))
        })
        .collect();
    let frequencies: BTreeMap<_, _> = after
        .frequencies
        .keys()
        .filter(|k| before.frequency(cfg, k) != after.frequency(cfg, k))
        .map(|k| (k.clone(), after.frequency(cfg, k)))
        .collect();
    let hours = (before.hours != after.hours).then(|| after.notification_hours(cfg));
    if hours.is_none() && channels.is_empty() && categories.is_empty() && frequencies.is_empty() {
        return None;
    }
    Some(PreferenceEvent::Changed {
        owner: owner.to_owned(),
        categories,
        channels,
        frequencies,
        hours,
    })
}

/// The store of each recipient's saved preferences, on the application's default database
/// connection or the one that [`CenterConfig::connection`](crate::CenterConfig::connection) names.
#[derive(Clone, Default)]
pub struct PreferenceStore {
    events: Option<Arc<dyn Fn(PreferenceEvent) + Send + Sync>>,
}

impl std::fmt::Debug for PreferenceStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreferenceStore")
            .field("events", &self.events.is_some())
            .finish()
    }
}

impl PreferenceStore {
    /// Create a store. The [`migrations`](crate::migrations) create its table.
    pub fn new() -> Self {
        Self { events: None }
    }

    /// Call `callback` with each effective change after its transaction commits.
    #[must_use]
    pub fn with_events(
        mut self,
        callback: impl Fn(PreferenceEvent) + Send + Sync + 'static,
    ) -> Self {
        self.events = Some(Arc::new(callback));
        self
    }

    pub(crate) async fn load(owner: &str) -> laravel::Result<StoredPreferences> {
        let saved: Option<Value> = crate::table("inertia_notification_preferences")
            .filter(col("owner").eq(owner))
            .value("settings")
            .await?;
        let mut stored: StoredPreferences = saved
            .map(serde_json::from_value)
            .transpose()?
            .unwrap_or_default();
        stored.owner = owner.to_owned();
        Ok(stored)
    }

    /// Load the saved preferences of an owner key. An owner who saved nothing gets the defaults.
    pub async fn get(&self, owner: &str) -> Result<StoredPreferences, PreferenceError> {
        Ok(Self::load(owner).await?)
    }

    async fn change(
        &self,
        owner: &str,
        cfg: &PreferenceConfig,
        now: Timestamp,
        change: impl FnOnce(&mut StoredPreferences) -> Result<(), PreferenceError>,
    ) -> Result<StoredPreferences, PreferenceError> {
        let (before, after) = crate::write(async || {
            let before = Self::load(owner).await?;
            let mut after = before.clone();
            change(&mut after)?;
            crate::table("inertia_notification_preferences")
                .upsert(
                    values! { owner: owner, settings: db::Value::json(&after) },
                    ["owner"],
                    ["settings"],
                )
                .await?;
            let schedule_changed =
                before.hours != after.hours || before.paused_until != after.paused_until;
            digest::reschedule(owner, cfg, &before, &after, schedule_changed, now).await?;
            Ok::<_, PreferenceError>((before, after))
        })
        .await?;
        if let Some(events) = &self.events
            && let Some(event) = change_event(owner, cfg, &before, &after, now)
        {
            events(event);
        }
        Ok(after)
    }

    /// Apply an update to an owner's preferences, reschedule their held digest items and return the
    /// saved preferences. Invalid input returns [`PreferenceError::Invalid`] and saves nothing.
    pub async fn update(
        &self,
        owner: &str,
        cfg: &PreferenceConfig,
        update: PreferenceUpdate,
        now: Timestamp,
    ) -> Result<StoredPreferences, PreferenceError> {
        self.change(owner, cfg, now, |stored| stored.apply(cfg, update))
            .await
    }

    /// Pause an owner's notifications until `until` and return the saved preferences. Return
    /// [`PreferenceError::Invalid`] when `until` is not after `now`.
    pub async fn pause(
        &self,
        owner: &str,
        cfg: &PreferenceConfig,
        until: Timestamp,
        now: Timestamp,
    ) -> Result<StoredPreferences, PreferenceError> {
        if until <= now {
            return Err(PreferenceError::invalid(
                "until",
                "Pause must end in the future",
            ));
        }
        self.change(owner, cfg, now, |stored| {
            stored.paused_until = Some(until);
            Ok(())
        })
        .await
    }

    /// End an owner's pause and return the saved preferences. Held items that are already due
    /// become eligible for the next digest run within notification hours.
    pub async fn resume(
        &self,
        owner: &str,
        cfg: &PreferenceConfig,
        now: Timestamp,
    ) -> Result<StoredPreferences, PreferenceError> {
        self.change(owner, cfg, now, |stored| {
            stored.paused_until = None;
            Ok(())
        })
        .await
    }
}

/// Preference operations scoped to one recipient of a configured notification center.
#[derive(Clone, Copy, Debug)]
pub struct RecipientPreferences<'a> {
    store: &'a PreferenceStore,
    config: &'a PreferenceConfig,
    recipient: &'a crate::Recipient,
    at: Option<Timestamp>,
}

impl crate::NotificationCenter {
    /// Return the preference operations for a recipient, evaluated at the current time.
    pub fn preferences_for<'a>(
        &'a self,
        recipient: &'a crate::Recipient,
    ) -> RecipientPreferences<'a> {
        RecipientPreferences {
            store: &self.preferences,
            config: &self.config.preferences,
            recipient,
            at: None,
        }
    }
}

impl<'a> RecipientPreferences<'a> {
    /// Evaluate pauses and schedules at the supplied instant. Reads still load the recipient's current settings.
    #[must_use]
    pub fn at(mut self, instant: Timestamp) -> Self {
        self.at = Some(instant);
        self
    }

    fn now(self) -> Timestamp {
        self.at.unwrap_or_else(Timestamp::now)
    }

    fn snapshot(self, stored: StoredPreferences) -> PreferenceSnapshot<'a> {
        PreferenceSnapshot {
            scope: self,
            stored,
        }
    }

    /// Load the recipient's current settings.
    pub async fn get(self) -> Result<PreferenceSnapshot<'a>, PreferenceError> {
        let stored = self.store.get(&self.recipient.owner()).await?;
        Ok(self.snapshot(stored))
    }

    /// Apply an update and return the committed settings. Hidden categories keep their saved
    /// choices and frequencies. Invalid input returns [`PreferenceError::Invalid`] and saves nothing.
    pub async fn update(
        self,
        mut changes: PreferenceUpdate,
    ) -> Result<PreferenceSnapshot<'a>, PreferenceError> {
        changes
            .preferences
            .retain(|key, _| self.recipient.shows_preference_category(key));
        changes
            .frequencies
            .retain(|key, _| self.recipient.shows_preference_category(key));
        let stored = self
            .store
            .update(&self.recipient.owner(), self.config, changes, self.now())
            .await?;
        Ok(self.snapshot(stored))
    }

    /// Pause the recipient's notifications until `until`. Return [`PreferenceError::Invalid`]
    /// when `until` is not in the future.
    pub async fn pause_until(
        self,
        until: Timestamp,
    ) -> Result<PreferenceSnapshot<'a>, PreferenceError> {
        self.pause(until, self.now()).await
    }

    /// Pause the recipient's notifications for `duration` from now. Return
    /// [`PreferenceError::Invalid`] when `duration` is not positive.
    pub async fn pause_for(
        self,
        duration: jiff::SignedDuration,
    ) -> Result<PreferenceSnapshot<'a>, PreferenceError> {
        let now = self.now();
        self.pause(now.checked_add(duration)?, now).await
    }

    async fn pause(
        self,
        until: Timestamp,
        now: Timestamp,
    ) -> Result<PreferenceSnapshot<'a>, PreferenceError> {
        let stored = self
            .store
            .pause(&self.recipient.owner(), self.config, until, now)
            .await?;
        Ok(self.snapshot(stored))
    }

    /// End the recipient's pause and return the committed settings.
    pub async fn resume(self) -> Result<PreferenceSnapshot<'a>, PreferenceError> {
        let stored = self
            .store
            .resume(&self.recipient.owner(), self.config, self.now())
            .await?;
        Ok(self.snapshot(stored))
    }
}

/// A single read or committed update. Checking more than one choice uses the same settings.
#[derive(Debug)]
pub struct PreferenceSnapshot<'a> {
    scope: RecipientPreferences<'a>,
    stored: StoredPreferences,
}

impl PreferenceSnapshot<'_> {
    /// The settings component's response, limited to the recipient's visible categories and
    /// translated for the recipient.
    pub fn listing(&self) -> Value {
        self.stored.listing_categories(
            self.scope.config,
            self.scope
                .config
                .categories
                .iter()
                .filter(|(key, _)| self.scope.recipient.shows_preference_category(key)),
            |key| (self.scope.recipient.translate)(key),
        )
    }

    /// The global switch for a preference channel key. Channels without a switch are on.
    pub fn channel_enabled(&self, channel: &str) -> bool {
        self.stored.channel_enabled(self.scope.config, channel)
    }

    /// Return whether a notification of `category` may go out on a delivery channel such as `mail`.
    /// Unlisted and locked categories are always allowed.
    pub fn allows(&self, category: &str, delivery_channel: &str) -> bool {
        self.stored
            .allows(self.scope.config, Some(category), delivery_channel)
    }

    /// Return the digest frequency of a category, or [`Frequency::Instant`] when it offers no digest.
    pub fn frequency(&self, category: &str) -> Frequency {
        self.stored.frequency(self.scope.config, category)
    }

    /// Return the recipient's timezone: the resolver's result, then the saved browser timezone,
    /// then the configured default.
    pub fn timezone(&self) -> TimeZone {
        self.stored.timezone(self.scope.config)
    }

    /// Return the recipient's notification hours, with the configured or default ranges for days
    /// they never changed.
    pub fn notification_hours(&self) -> NotificationHours {
        self.stored.notification_hours(self.scope.config)
    }

    /// Return whether the current instant falls within the recipient's notification hours.
    /// Always `true` when the configuration or the recipient has notification hours off.
    pub fn within_notification_hours(&self) -> bool {
        self.stored
            .within_notification_hours(self.scope.config, self.scope.now())
    }

    /// Return the end of the recipient's active pause, or `None` when they are not paused.
    pub fn paused_until(&self) -> Option<Timestamp> {
        self.stored
            .paused_until(self.scope.config, self.scope.now())
    }

    /// The current instant, or the end of the pause and the start of the next notification hours.
    pub fn next_delivery(&self) -> Result<Timestamp, PreferenceError> {
        self.stored
            .delivery_time(self.scope.config, self.scope.now())
    }
}
