//! What users see of each other: public profiles, the shared stats of a game, and rankings ([ADR 0076]). Every route
//! here takes only the cookie and `stats.view_public` ([ADR 0072]).
//!
//! Only eligible users count: active, not deleted, without a pending deletion, and with a public default visibility
//! ([ADR 0073]). Only public play counts. Overlapping time counts once and goes to tracked, then manual, then imported
//! ([ADR 0010]). "This week" is the last [`RANKING_WEEK_DAYS`] UTC days, today included, without the imported
//! offsets; "all time" adds them ([ADR 0071]). Seconds are `u32` and saturate at `u32::MAX`.
//!
//! [ADR 0010]: ../../../docs/decisions/0010-rankings-count-every-source.md
//! [ADR 0071]: ../../../docs/decisions/0071-s2-owner-decisions-deleted-user-game-saves-unverified-games-and-the-rolling-week.md
//! [ADR 0072]: ../../../docs/decisions/0072-c2-social-wire-types-their-release-and-the-s2-routes.md
//! [ADR 0073]: ../../../docs/decisions/0073-effective-visibility-the-private-session-and-private-mode-periods.md
//! [ADR 0076]: ../../../docs/decisions/0076-public-profiles-shared-game-stats-and-rankings.md

use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

use crate::{LivePresence, SourceSeconds, WireTime};

/// The most entries of one [`Ranking`], not counting [`Ranking::me`].
pub const RANKING_MAX_ENTRIES: u32 = 100;

/// The least seconds of the ranked value with which a user appears in a ranking or counts as a player in
/// [`GameStats`]: 1 minute.
pub const RANKING_MIN_SECONDS: u32 = 60;

/// The UTC days of a week window: today and the 6 days before it.
pub const RANKING_WEEK_DAYS: u32 = 7;

/// How long a replica keeps the sums of one ranking (per window and game) before it computes them again: 5 minutes.
pub const RANKING_CACHE_SECONDS: u32 = 300;

/// A user as other users see them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicUser {
    pub id: Uuid,
    pub username: String,
    /// `null` when the user has not set one; the web UI shows the username then.
    pub display_name: Option<String>,
    /// The ID of the user's current profile picture, for `GET /api/v1/pictures/{avatar}/{size}`; `null` without one
    /// (the web UI shows the initials then). Every logged-in user sees it, whatever the user's privacy settings
    /// ([ADR 0081], [ADR 0082]).
    ///
    /// [ADR 0081]: ../../../docs/decisions/0081-s3-owner-decisions-the-fold-sgdb-images-profile-pictures-avatars-and-the-audit-log-view.md
    /// [ADR 0082]: ../../../docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md
    pub avatar: Option<Uuid>,
}

/// A game as other users see it: always an identified game ([ADR 0071]).
///
/// A verified game is named by the catalog. An unverified one is named by the player's own display name of that user
/// game, so two players of one unverified game may show it under two names.
///
/// [ADR 0071]: ../../../docs/decisions/0071-s2-owner-decisions-deleted-user-game-saves-unverified-games-and-the-rolling-week.md
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicGame {
    /// The catalog game.
    pub game_id: Uuid,
    pub name: String,
    /// Whether the catalog row is verified. Only verified games have shared stats and per-game rankings.
    pub verified: bool,
    /// The catalog game's SGDB ID, for its icon or hero through the SGDB proxy; `null` for a game without one. At most
    /// [`MAX_SGDB_ID`](crate::MAX_SGDB_ID) ([ADR 0082]).
    ///
    /// [ADR 0082]: ../../../docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md
    #[specta(type = Option<u32>)]
    pub sgdb_id: Option<u64>,
}

/// Public seconds in one window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PeriodTotals {
    /// [`SourceSeconds::total`] of `sources`.
    pub total_seconds: u32,
    /// `offset` is always `0` in a week: the imported offsets have no date.
    pub sources: SourceSeconds,
}

/// A user's public seconds over every game, unidentified ones included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicTotals {
    pub week: PeriodTotals,
    pub all_time: PeriodTotals,
}

/// One identified, not deleted user game of a [`PublicProfile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicProfileGame {
    pub game: PublicGame,
    pub week: PeriodTotals,
    pub all_time: PeriodTotals,
}

/// `GET /api/v1/users/{id}`. An unknown, ineligible or deleted user is `404`, except the caller's own profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PublicProfile {
    pub user: PublicUser,
    /// When the account was created.
    pub member_since: WireTime,
    /// `false` only on the caller's own profile while their default visibility is `private`: others get `404`.
    pub visible_to_others: bool,
    /// The user's public live sessions, as in the feed, newest start first.
    pub now_playing: Vec<LivePresence>,
    pub totals: PublicTotals,
    /// The identified games with public time or an offset, the most played first. Unidentified games count only in
    /// `totals`.
    pub games: Vec<PublicProfileGame>,
}

/// One window of [`GameStats`]: anonymous sums.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct GameStatsWindow {
    /// The users with at least [`RANKING_MIN_SECONDS`] in the window.
    pub players: u32,
    /// [`SourceSeconds::total`] of `sources`.
    pub total_seconds: u32,
    pub sources: SourceSeconds,
}

/// `GET /api/v1/games/{game_id}/stats`: the shared stats of a verified catalog game; any other ID is `404`. As old as
/// the cached ranking of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct GameStats {
    pub game: PublicGame,
    pub week: GameStatsWindow,
    pub all_time: GameStatsWindow,
}

/// The window of a [`Ranking`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum RankingWindow {
    /// The last [`RANKING_WEEK_DAYS`] UTC days, without offsets.
    Week,
    /// Every day, plus the imported offsets.
    AllTime,
}

impl RankingWindow {
    /// The value as sent: `week` or `all_time`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Week => "week",
            Self::AllTime => "all_time",
        }
    }

    /// Parses [`RankingWindow::as_str`]'s output.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "week" => Some(Self::Week),
            "all_time" => Some(Self::AllTime),
            _ => None,
        }
    }
}

/// What a [`Ranking`] ranks by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum RankingBy {
    /// The sum of every source.
    #[default]
    Total,
    /// Tracked seconds only.
    Tracked,
}

impl RankingBy {
    /// The value as sent: `total` or `tracked`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Total => "total",
            Self::Tracked => "tracked",
        }
    }

    /// Parses [`RankingBy::as_str`]'s output.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "total" => Some(Self::Total),
            "tracked" => Some(Self::Tracked),
            _ => None,
        }
    }
}

/// The query of `GET /api/v1/rankings`. A bad value is `validation.invalid_body` on `query`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct RankingQuery {
    pub window: RankingWindow,
    /// A verified catalog game; any other ID is `404`. Without it the ranking is over every game, the unidentified
    /// ones too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub game_id: Option<Uuid>,
    /// [`RankingBy::Total`] when missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub by: Option<RankingBy>,
}

/// One user of a [`Ranking`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct RankingEntry {
    /// From 1. Ties share a rank (1, 1, 3) and are ordered by username.
    pub rank: u32,
    pub user: PublicUser,
    /// [`SourceSeconds::total`] of `sources`, whatever the ranking is by.
    pub total_seconds: u32,
    pub sources: SourceSeconds,
}

/// The answer of `GET /api/v1/rankings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Ranking {
    pub window: RankingWindow,
    pub by: RankingBy,
    /// The game of a per-game ranking; `null` for the overall ranking.
    pub game: Option<PublicGame>,
    /// The first UTC day of a week, `YYYY-MM-DD`; `null` for all time.
    pub from_day: Option<String>,
    /// The last UTC day of a week (today), `YYYY-MM-DD`, included; `null` for all time.
    pub to_day: Option<String>,
    /// When the sums were computed; at most [`RANKING_CACHE_SECONDS`] old.
    pub computed_at: WireTime,
    /// At most [`RANKING_MAX_ENTRIES`], best first.
    pub entries: Vec<RankingEntry>,
    /// The caller's own entry when they are eligible and ranked below `entries`; else `null`.
    pub me: Option<RankingEntry>,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn uuid(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }

    fn t(s: &str) -> WireTime {
        s.parse().unwrap()
    }

    fn sources(tracked: u32, offset: u32) -> SourceSeconds {
        SourceSeconds {
            tracked,
            manual: 0,
            imported: 0,
            offset,
        }
    }

    fn period(tracked: u32, offset: u32) -> PeriodTotals {
        PeriodTotals {
            total_seconds: tracked + offset,
            sources: sources(tracked, offset),
        }
    }

    fn period_json(tracked: u32, offset: u32) -> Value {
        json!({
            "total_seconds": tracked + offset,
            "sources": { "tracked": tracked, "manual": 0, "imported": 0, "offset": offset },
        })
    }

    fn user() -> PublicUser {
        PublicUser {
            id: uuid(1),
            username: "peti".to_owned(),
            display_name: None,
            avatar: None,
        }
    }

    fn game() -> PublicGame {
        PublicGame {
            game_id: uuid(2),
            name: "Celeste".to_owned(),
            verified: true,
            sgdb_id: Some(2_590),
        }
    }

    fn round_trip<T>(item: &T, value: Value)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(item).unwrap(), value);
        assert_eq!(&serde_json::from_value::<T>(value).unwrap(), item);
    }

    #[test]
    fn profile_has_the_documented_shape() {
        let profile = PublicProfile {
            user: PublicUser {
                display_name: Some("Peti".to_owned()),
                avatar: Some(uuid(8)),
                ..user()
            },
            member_since: t("2026-01-02T03:04:05Z"),
            visible_to_others: true,
            now_playing: vec![LivePresence {
                id: uuid(7),
                user: user(),
                game: game(),
                started_at: t("2026-12-20T10:00:00Z"),
            }],
            totals: PublicTotals {
                week: period(3600, 0),
                all_time: period(7200, 600),
            },
            games: vec![PublicProfileGame {
                game: PublicGame {
                    game_id: uuid(3),
                    name: "my own name".to_owned(),
                    verified: false,
                    sgdb_id: None,
                },
                week: period(60, 0),
                all_time: period(60, 600),
            }],
        };
        let value = json!({
            "user": {
                "id": uuid(1).to_string(),
                "username": "peti",
                "display_name": "Peti",
                "avatar": uuid(8).to_string(),
            },
            "member_since": "2026-01-02T03:04:05.000Z",
            "visible_to_others": true,
            "now_playing": [{
                "id": uuid(7).to_string(),
                "user": { "id": uuid(1).to_string(), "username": "peti", "display_name": null, "avatar": null },
                "game": { "game_id": uuid(2).to_string(), "name": "Celeste", "verified": true, "sgdb_id": 2_590 },
                "started_at": "2026-12-20T10:00:00.000Z",
            }],
            "totals": { "week": period_json(3600, 0), "all_time": period_json(7200, 600) },
            "games": [{
                "game": { "game_id": uuid(3).to_string(), "name": "my own name", "verified": false, "sgdb_id": null },
                "week": period_json(60, 0),
                "all_time": period_json(60, 600),
            }],
        });
        round_trip(&profile, value);
    }

    #[test]
    fn game_stats_have_the_documented_shape() {
        let stats = GameStats {
            game: game(),
            week: GameStatsWindow {
                players: 2,
                total_seconds: 120,
                sources: sources(120, 0),
            },
            all_time: GameStatsWindow {
                players: 3,
                total_seconds: 1120,
                sources: sources(120, 1000),
            },
        };
        let value = json!({
            "game": { "game_id": uuid(2).to_string(), "name": "Celeste", "verified": true, "sgdb_id": 2_590 },
            "week": {
                "players": 2,
                "total_seconds": 120,
                "sources": { "tracked": 120, "manual": 0, "imported": 0, "offset": 0 },
            },
            "all_time": {
                "players": 3,
                "total_seconds": 1120,
                "sources": { "tracked": 120, "manual": 0, "imported": 0, "offset": 1000 },
            },
        });
        round_trip(&stats, value);
    }

    #[test]
    fn windows_and_orders_round_trip_as_strings() {
        for (window, text) in [
            (RankingWindow::Week, "week"),
            (RankingWindow::AllTime, "all_time"),
        ] {
            assert_eq!(window.as_str(), text);
            assert_eq!(serde_json::to_value(window).unwrap(), json!(text));
            assert_eq!(RankingWindow::parse(text), Some(window));
        }
        assert_eq!(RankingWindow::parse("allTime"), None);
        for (by, text) in [(RankingBy::Total, "total"), (RankingBy::Tracked, "tracked")] {
            assert_eq!(by.as_str(), text);
            assert_eq!(serde_json::to_value(by).unwrap(), json!(text));
            assert_eq!(RankingBy::parse(text), Some(by));
        }
        assert_eq!(RankingBy::parse("manual"), None);
        assert_eq!(RankingBy::default(), RankingBy::Total);
    }

    #[test]
    fn ranking_query_takes_optional_fields_and_refuses_unknown_ones() {
        let query: RankingQuery = serde_json::from_value(json!({ "window": "week" })).unwrap();
        assert_eq!(
            query,
            RankingQuery {
                window: RankingWindow::Week,
                game_id: None,
                by: None,
            }
        );
        assert_eq!(
            serde_json::to_value(query).unwrap(),
            json!({ "window": "week" })
        );
        let query = RankingQuery {
            window: RankingWindow::AllTime,
            game_id: Some(uuid(2)),
            by: Some(RankingBy::Tracked),
        };
        round_trip(
            &query,
            json!({ "window": "all_time", "game_id": uuid(2).to_string(), "by": "tracked" }),
        );
        assert!(serde_json::from_value::<RankingQuery>(json!({})).is_err());
        assert!(serde_json::from_value::<RankingQuery>(json!({ "window": "month" })).is_err());
        assert!(
            serde_json::from_value::<RankingQuery>(json!({ "window": "week", "by": "manual" }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<RankingQuery>(json!({ "window": "week", "game_id": "x" }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<RankingQuery>(json!({ "window": "week", "limit": 10 }))
                .is_err()
        );
    }

    #[test]
    fn ranking_has_the_documented_shape() {
        let entry = |rank, username: &str, tracked| RankingEntry {
            rank,
            user: PublicUser {
                username: username.to_owned(),
                ..user()
            },
            total_seconds: tracked,
            sources: sources(tracked, 0),
        };
        let entry_json = |rank, username: &str, tracked| {
            json!({
                "rank": rank,
                "user": { "id": uuid(1).to_string(), "username": username, "display_name": null, "avatar": null },
                "total_seconds": tracked,
                "sources": { "tracked": tracked, "manual": 0, "imported": 0, "offset": 0 },
            })
        };
        let week = Ranking {
            window: RankingWindow::Week,
            by: RankingBy::Total,
            game: Some(game()),
            from_day: Some("2026-12-14".to_owned()),
            to_day: Some("2026-12-20".to_owned()),
            computed_at: t("2026-12-20T12:00:00Z"),
            entries: vec![entry(1, "a", 600), entry(1, "b", 600), entry(3, "c", 60)],
            me: Some(entry(104, "peti", 60)),
        };
        let value = json!({
            "window": "week",
            "by": "total",
            "game": { "game_id": uuid(2).to_string(), "name": "Celeste", "verified": true, "sgdb_id": 2_590 },
            "from_day": "2026-12-14",
            "to_day": "2026-12-20",
            "computed_at": "2026-12-20T12:00:00.000Z",
            "entries": [entry_json(1, "a", 600), entry_json(1, "b", 600), entry_json(3, "c", 60)],
            "me": entry_json(104, "peti", 60),
        });
        round_trip(&week, value);

        let all_time = Ranking {
            window: RankingWindow::AllTime,
            by: RankingBy::Tracked,
            game: None,
            from_day: None,
            to_day: None,
            computed_at: t("2026-12-20T12:00:00Z"),
            entries: vec![],
            me: None,
        };
        let value = json!({
            "window": "all_time",
            "by": "tracked",
            "game": null,
            "from_day": null,
            "to_day": null,
            "computed_at": "2026-12-20T12:00:00.000Z",
            "entries": [],
            "me": null,
        });
        round_trip(&all_time, value);
    }
}
