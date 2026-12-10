//! The daily budget of Open-Meteo calls, shared by every isolate and data center.
//!
//! One [`UpstreamBudget`] Durable Object per UTC date counts the calls made that day. The Worker
//! asks it before each upstream fetch (cache misses only); once the cap is reached it refuses until
//! 00:00 UTC, when the next date's object starts from zero.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use worker::{
    console_warn, durable_object, DurableObject, Env, Error, Request, Response, Result, State,
};

/// Binding of the Durable Object in `wrangler.toml`.
pub const BINDING: &str = "UPSTREAM_BUDGET";
/// The `wrangler.toml` var that sets the cap.
pub const CAP_VAR: &str = "UPSTREAM_DAILY_CAP";
/// Calls per day when `UPSTREAM_DAILY_CAP` is not set: headroom under Open-Meteo's 10,000.
pub const DEFAULT_DAILY_CAP: u32 = 8000;

/// An object is cleared this long after its first call, well after its date has passed.
const KEEP_FOR: Duration = Duration::from_secs(48 * 3600);

/// The outcome of asking for one upstream call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Take {
    pub allowed: bool,
    /// Calls counted today, this one included if it was allowed.
    pub used: u32,
    /// This call took the count past 80% of the cap.
    pub passed_warning: bool,
}

/// Decides one call when `used` calls have been made today under `cap`.
pub fn take(used: u32, cap: u32) -> Take {
    if used >= cap {
        return Take {
            allowed: false,
            used,
            passed_warning: false,
        };
    }
    let past_warning = |n: u32| u64::from(n) * 5 > u64::from(cap) * 4;
    Take {
        allowed: true,
        used: used + 1,
        passed_warning: !past_warning(used) && past_warning(used + 1),
    }
}

/// The cap from the `UPSTREAM_DAILY_CAP` var, `None` if it is not a whole number.
pub fn parse_cap(raw: &str) -> Option<u32> {
    raw.trim().parse().ok()
}

/// Names the object that counts `now`'s calls, e.g. `2026-12-10`.
pub fn day_key(now: DateTime<Utc>) -> String {
    now.format("%Y-%m-%d").to_string()
}

/// Whole seconds from `now` until the next 00:00 UTC, at least 1.
pub fn seconds_until_utc_midnight(now: DateTime<Utc>) -> u32 {
    let midnight = now
        .date_naive()
        .succ_opt()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .expect("tomorrow is in range")
        .and_utc();
    let millis = (midnight - now).num_milliseconds();
    u32::try_from((millis + 999) / 1000)
        .unwrap_or(86_400)
        .max(1)
}

#[derive(Deserialize)]
struct Row {
    used: u32,
}

/// Counts one UTC date's Open-Meteo calls. `GET /take?cap=N` answers a [`Take`] as JSON.
#[durable_object(alarm)]
pub struct UpstreamBudget {
    state: State,
}

impl DurableObject for UpstreamBudget {
    fn new(state: State, _env: Env) -> Self {
        UpstreamBudget { state }
    }

    async fn fetch(&self, req: Request) -> Result<Response> {
        let url = req.url()?;
        let cap = url
            .query_pairs()
            .find(|(k, _)| k == "cap")
            .and_then(|(_, v)| parse_cap(&v))
            .ok_or_else(|| Error::RustError("cap is required".into()))?;
        let storage = self.state.storage();
        let sql = storage.sql();
        // Read and write without awaiting in between: no other request runs in the object meanwhile.
        sql.exec(
            "CREATE TABLE IF NOT EXISTS budget (id INTEGER PRIMARY KEY CHECK (id = 0), used INTEGER NOT NULL)",
            None,
        )?;
        let rows: Vec<Row> = sql.exec("SELECT used FROM budget", None)?.to_array()?;
        let first_call = rows.is_empty();
        let t = take(rows.first().map_or(0, |r| r.used), cap);
        if t.allowed {
            sql.exec(
                "INSERT INTO budget (id, used) VALUES (0, ?) ON CONFLICT (id) DO UPDATE SET used = excluded.used",
                vec![i64::from(t.used).into()],
            )?;
        }
        if t.passed_warning {
            console_warn!(
                "Open-Meteo calls today passed 80% of the daily cap: {} of {cap}",
                t.used
            );
        }
        if first_call {
            if let Err(e) = storage.set_alarm(KEEP_FOR).await {
                console_warn!("could not schedule clearing the upstream budget: {e}");
            }
        }
        Response::from_json(&t)
    }

    async fn alarm(&self) -> Result<Response> {
        self.state.storage().delete_all().await?;
        Response::empty()
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn calls_are_allowed_up_to_the_cap_then_refused() {
        let mut used = 0;
        for n in 1..=3 {
            let t = take(used, 3);
            assert!(t.allowed, "call {n}");
            assert_eq!(t.used, n);
            used = t.used;
        }
        let refused = take(used, 3);
        assert!(!refused.allowed);
        assert_eq!(refused.used, 3);
        assert!(!take(0, 0).allowed);
    }

    #[test]
    fn the_warning_fires_once_when_the_count_passes_80_percent() {
        let warned: Vec<u32> = (0..8000)
            .map(|used| take(used, 8000))
            .filter(|t| t.passed_warning)
            .map(|t| t.used)
            .collect();
        assert_eq!(warned, vec![6401]);
        // 80% of 3 is 2.4: the third call passes it.
        assert!(take(2, 3).passed_warning);
        assert!(!take(1, 3).passed_warning);
        assert!(!take(3, 3).passed_warning);
    }

    #[test]
    fn the_cap_var_must_be_a_whole_number() {
        assert_eq!(parse_cap("3"), Some(3));
        assert_eq!(parse_cap(" 8000 "), Some(8000));
        assert_eq!(parse_cap("lots"), None);
        assert_eq!(parse_cap("-1"), None);
    }

    #[test]
    fn each_utc_date_has_its_own_counter() {
        let late = Utc.with_ymd_and_hms(2026, 12, 10, 23, 59, 59).unwrap();
        assert_eq!(day_key(late), "2026-12-10");
        assert_eq!(day_key(late + chrono::Duration::seconds(1)), "2026-12-11");
    }

    #[test]
    fn wrangler_toml_sets_the_default_cap_and_binds_the_object() {
        let toml = include_str!("../wrangler.toml");
        let cap = format!("{CAP_VAR} = \"{DEFAULT_DAILY_CAP}\"");
        assert!(toml.contains(&cap), "wrangler.toml lacks {cap}");
        assert!(toml.contains(&format!("name = \"{BINDING}\"")));
        assert!(toml.contains("class_name = \"UpstreamBudget\""));
        assert!(toml.contains("new_sqlite_classes = [\"UpstreamBudget\"]"));
    }

    #[test]
    fn retry_waits_until_the_next_utc_midnight() {
        let at = |h, m, s| Utc.with_ymd_and_hms(2026, 12, 10, h, m, s).unwrap();
        assert_eq!(seconds_until_utc_midnight(at(0, 0, 0)), 86_400);
        assert_eq!(seconds_until_utc_midnight(at(12, 0, 0)), 43_200);
        assert_eq!(seconds_until_utc_midnight(at(23, 59, 59)), 1);
        let just_before = at(23, 59, 59) + chrono::Duration::milliseconds(999);
        assert_eq!(seconds_until_utc_midnight(just_before), 1);
        let just_after = at(12, 0, 0) + chrono::Duration::milliseconds(1);
        assert_eq!(seconds_until_utc_midnight(just_after), 43_200);
    }
}
