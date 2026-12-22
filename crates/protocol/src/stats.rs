//! Totals and the stats over a range of the web UI ([ADR 0048], [ADR 0098]). All routes need the cookie session.
//!
//! Totals count the user's own sessions of every visibility. Overlapping time within one user game counts once,
//! across devices and sources, and goes to tracked, then manual, then imported ([ADR 0010]). The all-time total adds
//! the imported offsets.
//!
//! [ADR 0010]: ../../../docs/decisions/0010-rankings-count-every-source.md
//! [ADR 0048]: ../../../docs/decisions/0048-the-m6-web-ui-games-sessions-stats-devices-consent.md
//! [ADR 0098]: ../../../docs/decisions/0098-stats-over-long-ranges-buckets-and-the-split-per-game.md

use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

use crate::{UserGame, WireTime};

/// The most days of one [`DailyStatsQuery`], `from` and `to` included: 20 years.
pub const STATS_MAX_DAYS: u32 = 7_320;

/// The most buckets of one [`DailyStats`]. `day` covers a year with it, `week` more than 7 years, and `month` every
/// range of at most [`STATS_MAX_DAYS`].
pub const STATS_MAX_BUCKETS: u32 = 400;

/// The most games that [`DailyStats`] names; the rest is one number per bucket.
pub const STATS_TOP_GAMES: u32 = 10;

/// Seconds by source, after the overlap rule. `offset` is the imported v2 playtime, which has no date.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SourceSeconds {
    pub tracked: u32,
    pub manual: u32,
    pub imported: u32,
    pub offset: u32,
}

impl SourceSeconds {
    /// The sum of the four, saturating.
    pub fn total(&self) -> u32 {
        self.tracked
            .saturating_add(self.manual)
            .saturating_add(self.imported)
            .saturating_add(self.offset)
    }
}

/// The all-time totals of one user game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Totals {
    /// [`SourceSeconds::total`] of `sources`.
    pub total_seconds: u32,
    pub sources: SourceSeconds,
    /// The number of stored sessions.
    pub session_count: u32,
    /// The latest `ended_at`; `null` without sessions.
    pub last_played: Option<WireTime>,
}

/// `GET /api/v1/user-games/{id}`: the user game with its totals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct UserGameDetail {
    pub user_game: UserGame,
    pub totals: Totals,
}

/// The query of `GET /api/v1/stats/games`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct GameTotalsQuery {
    /// The browser's IANA time zone. An unknown zone is `422 validation.failed` with
    /// `validation.time_zone_unknown`.
    pub tz: String,
}

/// One entry of `GET /api/v1/stats/games` (a list, one per user game that is not deleted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct GameTotals {
    pub user_game_id: Uuid,
    pub totals: Totals,
}

/// The length of the buckets of [`DailyStats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum StatsUnit {
    /// One local day.
    Day,
    /// Seven local days from [`DailyStatsQuery::week_start`].
    Week,
    /// One calendar month.
    Month,
}

/// The first day of a week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum WeekStart {
    Monday,
    Sunday,
    Saturday,
}

/// The query of `GET /api/v1/stats/daily`. Every field is required. A missing or unknown field, or an unknown
/// `unit` or `week_start`, is `validation.invalid_body` on `query`; a bad date is the same code on `from` or `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct DailyStatsQuery {
    /// The first local day, `YYYY-MM-DD`. After `to` it is `validation.out_of_range`.
    pub from: String,
    /// The last local day, `YYYY-MM-DD`, included. More than [`STATS_MAX_DAYS`] days, both ends included, are
    /// `validation.out_of_range` on `to`.
    pub to: String,
    /// The browser's IANA time zone; days start and end by its rules, DST included ([ADR 0022]). An unknown zone is
    /// `validation.time_zone_unknown`.
    ///
    /// [ADR 0022]: ../../../docs/decisions/0022-time-zones-and-dst-for-stats.md
    pub tz: String,
    /// The length of a bucket. A unit that cuts an allowed range into more than [`STATS_MAX_BUCKETS`] buckets is
    /// `validation.out_of_range` on `unit`: a longer unit fits.
    pub unit: StatsUnit,
    /// The first day of a week. Required for every unit, so that the query has one shape; only
    /// [`StatsUnit::Week`] uses it, and it changes nothing for the others.
    pub week_start: WeekStart,
}

/// The seconds of one user game over the whole range of a [`DailyStats`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct GameSeconds {
    pub user_game_id: Uuid,
    /// `0` for a game with less than one second in the range.
    pub seconds: u32,
}

/// One run of whole local days of [`DailyStats`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct StatsBucket {
    /// The first local day, `YYYY-MM-DD`.
    pub from: String,
    /// The last local day, `YYYY-MM-DD`, included. The same as `from` in a bucket of one day.
    pub to: String,
    /// The seconds of each game of [`DailyStats::games`], in the same order and of the same length; `0` for a game
    /// without play in this bucket.
    pub values: Vec<u32>,
    /// The seconds of all other games together.
    pub other: u32,
}

/// The answer of `GET /api/v1/stats/daily`: the range of the query in buckets, split per game.
///
/// What a reader can rely on:
///
/// - `buckets` has 1 to [`STATS_MAX_BUCKETS`] entries, in order, also the empty ones. They cover the range without a
///   gap or an overlap: the first starts on the query's `from`, each next one on the day after the `to` of the one
///   before it, and the last ends on the query's `to`. The first and the last can be shorter than the unit.
/// - `values.len() == games.len()` in every bucket.
/// - `other_games` is `0` when `games` has fewer than [`STATS_TOP_GAMES`] entries, and then every `other` is `0`.
/// - Each number is computed in milliseconds and rounded down to whole seconds once. So the `values` of one game add up
///   to its `seconds` or to a little less: less than one second per bucket. They never add up to more.
/// - Overlapping sessions of one game count once, but two games played at the same time both count. So the numbers of
///   one bucket can add up to more than its length.
/// - Numbers saturate at `u32::MAX`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct DailyStats {
    /// The unit of the query.
    pub unit: StatsUnit,
    /// The games with the most time in the range, the longest first, at most [`STATS_TOP_GAMES`]; empty without play.
    /// A tie goes to the smaller ID. The order follows the milliseconds, so two games with equal `seconds` are not
    /// always in the order of their IDs. Imported offsets have no date and never count here, and neither do deleted
    /// user games.
    pub games: Vec<GameSeconds>,
    /// The number of games with time in the range that are not in `games`: those behind [`StatsBucket::other`].
    pub other_games: u32,
    pub buckets: Vec<StatsBucket>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn shapes_are_pinned() {
        let id = Uuid::from_bytes([4; 16]);
        let totals = Totals {
            total_seconds: 4600,
            sources: SourceSeconds {
                tracked: 3000,
                manual: 500,
                imported: 100,
                offset: 1000,
            },
            session_count: 3,
            last_played: Some("2026-12-18T10:00:00Z".parse().unwrap()),
        };
        assert_eq!(totals.sources.total(), totals.total_seconds);
        let value = json!({
            "user_game_id": id.to_string(),
            "totals": {
                "total_seconds": 4600,
                "sources": { "tracked": 3000, "manual": 500, "imported": 100, "offset": 1000 },
                "session_count": 3,
                "last_played": "2026-12-18T10:00:00.000Z",
            },
        });
        let entry = GameTotals {
            user_game_id: id,
            totals,
        };
        assert_eq!(serde_json::to_value(&entry).unwrap(), value);
        assert_eq!(serde_json::from_value::<GameTotals>(value).unwrap(), entry);
    }

    #[test]
    fn constants_follow_the_adr() {
        assert_eq!(STATS_MAX_DAYS, 7_320);
        assert_eq!(STATS_MAX_BUCKETS, 400);
        assert_eq!(STATS_TOP_GAMES, 10);
    }

    #[test]
    fn daily_stats_have_the_documented_shape() {
        let (first, second) = (Uuid::from_bytes([9; 16]), Uuid::from_bytes([4; 16]));
        let daily = DailyStats {
            unit: StatsUnit::Week,
            games: vec![
                GameSeconds {
                    user_game_id: first,
                    // One more than its values add up to: each number is rounded down by itself.
                    seconds: 5401,
                },
                GameSeconds {
                    user_game_id: second,
                    seconds: 60,
                },
            ],
            other_games: 0,
            buckets: vec![
                StatsBucket {
                    from: "2026-12-12".to_owned(),
                    to: "2026-12-13".to_owned(),
                    values: vec![1800, 0],
                    other: 0,
                },
                StatsBucket {
                    from: "2026-12-14".to_owned(),
                    to: "2026-12-20".to_owned(),
                    values: vec![3600, 60],
                    other: 0,
                },
            ],
        };
        let value = json!({
            "unit": "week",
            "games": [
                { "user_game_id": first.to_string(), "seconds": 5401 },
                { "user_game_id": second.to_string(), "seconds": 60 },
            ],
            "other_games": 0,
            "buckets": [
                { "from": "2026-12-12", "to": "2026-12-13", "values": [1800, 0], "other": 0 },
                { "from": "2026-12-14", "to": "2026-12-20", "values": [3600, 60], "other": 0 },
            ],
        });
        assert_eq!(serde_json::to_value(&daily).unwrap(), value);
        assert_eq!(serde_json::from_value::<DailyStats>(value).unwrap(), daily);

        // A range without play still has its buckets.
        let empty = DailyStats {
            unit: StatsUnit::Day,
            games: vec![],
            other_games: 0,
            buckets: vec![StatsBucket {
                from: "2026-12-18".to_owned(),
                to: "2026-12-18".to_owned(),
                values: vec![],
                other: 0,
            }],
        };
        let value = json!({
            "unit": "day",
            "games": [],
            "other_games": 0,
            "buckets": [{ "from": "2026-12-18", "to": "2026-12-18", "values": [], "other": 0 }],
        });
        assert_eq!(serde_json::to_value(&empty).unwrap(), value);
        assert_eq!(serde_json::from_value::<DailyStats>(value).unwrap(), empty);
    }

    #[test]
    fn units_and_week_starts_are_pinned() {
        for (unit, name) in [
            (StatsUnit::Day, "day"),
            (StatsUnit::Week, "week"),
            (StatsUnit::Month, "month"),
        ] {
            assert_eq!(serde_json::to_value(unit).unwrap(), json!(name));
            assert_eq!(
                serde_json::from_value::<StatsUnit>(json!(name)).unwrap(),
                unit
            );
        }
        for (week_start, name) in [
            (WeekStart::Monday, "monday"),
            (WeekStart::Sunday, "sunday"),
            (WeekStart::Saturday, "saturday"),
        ] {
            assert_eq!(serde_json::to_value(week_start).unwrap(), json!(name));
            assert_eq!(
                serde_json::from_value::<WeekStart>(json!(name)).unwrap(),
                week_start
            );
        }
        assert!(serde_json::from_value::<StatsUnit>(json!("year")).is_err());
        assert!(serde_json::from_value::<StatsUnit>(json!("Day")).is_err());
        assert!(serde_json::from_value::<WeekStart>(json!("friday")).is_err());
    }

    #[test]
    fn the_daily_query_requires_every_field() {
        for unit in ["day", "week", "month"] {
            let value = json!({
                "from": "2026-12-12",
                "to": "2026-12-18",
                "tz": "Europe/Budapest",
                "unit": unit,
                "week_start": "monday",
            });
            let query: DailyStatsQuery = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(query.week_start, WeekStart::Monday);
            assert_eq!(serde_json::to_value(&query).unwrap(), value);

            // `week_start` too, also for the units that do not use it.
            for field in ["from", "to", "tz", "unit", "week_start"] {
                let mut missing = value.clone();
                missing.as_object_mut().unwrap().remove(field);
                assert!(
                    serde_json::from_value::<DailyStatsQuery>(missing).is_err(),
                    "{unit} without {field}"
                );
            }

            let mut unknown = value;
            unknown["game_id"] = json!("x");
            assert!(serde_json::from_value::<DailyStatsQuery>(unknown).is_err());
        }
    }
}
