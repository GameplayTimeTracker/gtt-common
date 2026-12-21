//! Presence: the live sessions that a desktop reports, and the "now playing" feed of the web UI ([ADR 0075]).
//!
//! A desktop sends `PUT /api/v1/presence/{local_game_id}` (bearer) with a [`PresenceUpdate`] when a game starts and
//! every [`PRESENCE_HEARTBEAT_SECONDS`] while it runs, and `DELETE` on the same path when it ends (`204`, also when
//! nothing is live). Without a heartbeat for [`PRESENCE_STALE_SECONDS`] the server deletes the live session. A game
//! without a mapping on this device, or a deleted user game, is `409 games.not_mapped`.
//!
//! The web UI reads `GET /api/v1/presence` ([`PresenceFeed`]) or the Server-Sent Events of
//! `GET /api/v1/presence/stream` (cookie, `stats.view_public`): `retry:` [`PRESENCE_RETRY_MS`], then a
//! [`PRESENCE_EVENT_SNAPSHOT`], then [`PRESENCE_EVENT_START`] and [`PRESENCE_EVENT_END`] events, with a comment line
//! every [`PRESENCE_KEEPALIVE_SECONDS`]. A stream ends after [`PRESENCE_STREAM_LIFETIME_SECONDS`]; the browser
//! reconnects and gets a new snapshot. Only public live sessions of identified games appear ([ADR 0071],
//! [ADR 0073]). The device is never named.
//!
//! [ADR 0071]: ../../../docs/decisions/0071-s2-owner-decisions-deleted-user-game-saves-unverified-games-and-the-rolling-week.md
//! [ADR 0073]: ../../../docs/decisions/0073-effective-visibility-the-private-session-and-private-mode-periods.md
//! [ADR 0075]: ../../../docs/decisions/0075-presence-the-sse-feed-and-the-relay-between-replicas.md

use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

use crate::{
    PublicGame, PublicUser, SESSION_FUTURE_SLACK_SECONDS, SESSION_MAX_SECONDS, Visibility,
    WireTime, codes,
};

/// How often a desktop repeats the `PUT` of a running game.
pub const PRESENCE_HEARTBEAT_SECONDS: u32 = 60;

/// A live session without a heartbeat for this long is deleted, and the feed gets an `end`: 3 minutes.
pub const PRESENCE_STALE_SECONDS: u32 = 180;

/// The most live sessions of one user, over every device. One more is `409 presence.too_many`.
pub const PRESENCE_MAX_LIVE_PER_USER: u32 = 16;

/// The most SSE streams of one user on one replica. One more is `429 rate_limited` with `Retry-After: 5`.
pub const PRESENCE_STREAMS_PER_USER: u32 = 4;

/// The most SSE streams of one replica. One more is `503 presence.busy` with `Retry-After: 30`.
pub const PRESENCE_STREAMS_PER_REPLICA: u32 = 256;

/// The interval of the comment line that keeps proxies from closing a stream.
pub const PRESENCE_KEEPALIVE_SECONDS: u32 = 25;

/// How long a stream lives before the server ends it: 5 minutes.
pub const PRESENCE_STREAM_LIFETIME_SECONDS: u32 = 300;

/// The `retry:` of a stream: how long the browser waits before it reconnects.
pub const PRESENCE_RETRY_MS: u32 = 5000;

/// The SSE event with the whole feed: its data is a [`PresenceFeed`]. The first event of a stream, and sent again
/// instead of events that a stream missed.
pub const PRESENCE_EVENT_SNAPSHOT: &str = "snapshot";

/// The SSE event of a live session that became public or changed its `started_at`: its data is a [`LivePresence`]. A
/// start for an `id` that the client has replaces that entry.
pub const PRESENCE_EVENT_START: &str = "start";

/// The SSE event of a live session that left the feed: its data is a [`PresenceEnd`].
pub const PRESENCE_EVENT_END: &str = "end";

/// `PUT /api/v1/presence/{local_game_id}` (a device): the start of a live session and every heartbeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct PresenceUpdate {
    /// When the game started, by the desktop's clock.
    pub started_at: WireTime,
    /// The desktop's value. The server stores a stricter one when the user is private, and a live session that was
    /// private once stays private ([ADR 0073]).
    ///
    /// [ADR 0073]: ../../../docs/decisions/0073-effective-visibility-the-private-session-and-private-mode-periods.md
    pub visibility: Visibility,
}

impl PresenceUpdate {
    /// The server's time check. `Err` carries the field and the code for the `details` of `validation.failed`:
    /// `("started_at", "validation.out_of_range")` when `started_at` is more than
    /// [`SESSION_FUTURE_SLACK_SECONDS`] after `now` or more than [`SESSION_MAX_SECONDS`] (7 days) before it.
    pub fn check(&self, now: WireTime) -> Result<(), (&'static str, &'static str)> {
        let (start, now) = (self.started_at.unix_ms(), now.unix_ms());
        if start > now + i64::from(SESSION_FUTURE_SLACK_SECONDS) * 1000
            || start < now - i64::from(SESSION_MAX_SECONDS) * 1000
        {
            return Err(("started_at", codes::VALIDATION_OUT_OF_RANGE));
        }
        Ok(())
    }
}

/// The answer of the presence `PUT`: the stored, effective visibility, so a desktop can show that the server keeps
/// the session private.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PresenceAck {
    pub visibility: Visibility,
}

/// One public live session in the feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LivePresence {
    /// The live session. A heartbeat keeps it; a start after the session went stale gets a new one.
    pub id: Uuid,
    pub user: PublicUser,
    pub game: PublicGame,
    pub started_at: WireTime,
}

/// `GET /api/v1/presence`, and the data of a [`PRESENCE_EVENT_SNAPSHOT`]: the public live sessions, newest start
/// first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PresenceFeed {
    pub entries: Vec<LivePresence>,
}

/// The data of a [`PRESENCE_EVENT_END`]: the live session `id` of `user_id` ended, went stale, turned private, or its
/// user stopped being eligible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PresenceEnd {
    pub id: Uuid,
    pub user_id: Uuid,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn uuid(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }

    fn t(s: &str) -> WireTime {
        s.parse().unwrap()
    }

    fn update(started_at: &str) -> PresenceUpdate {
        PresenceUpdate {
            started_at: t(started_at),
            visibility: Visibility::Public,
        }
    }

    #[test]
    fn update_and_ack_have_the_documented_shape() {
        let value = json!({ "started_at": "2026-12-20T10:00:00.000Z", "visibility": "public" });
        let request = update("2026-12-20T10:00:00Z");
        assert_eq!(serde_json::to_value(request).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<PresenceUpdate>(value.clone()).unwrap(),
            request
        );
        let mut extra = value;
        extra["device_game_ref"] = json!("x");
        assert!(serde_json::from_value::<PresenceUpdate>(extra).is_err());
        assert!(
            serde_json::from_value::<PresenceUpdate>(
                json!({ "started_at": "2026-12-20T10:00:00.000Z" })
            )
            .is_err()
        );

        let ack = PresenceAck {
            visibility: Visibility::Private,
        };
        let value = json!({ "visibility": "private" });
        assert_eq!(serde_json::to_value(ack).unwrap(), value);
        assert_eq!(serde_json::from_value::<PresenceAck>(value).unwrap(), ack);
    }

    #[test]
    fn feed_and_events_have_the_documented_shape() {
        let entry = LivePresence {
            id: uuid(7),
            user: PublicUser {
                id: uuid(1),
                username: "peti".to_owned(),
                display_name: Some("Peti".to_owned()),
                avatar: Some(uuid(8)),
            },
            game: PublicGame {
                game_id: uuid(2),
                name: "Celeste".to_owned(),
                verified: false,
                sgdb_id: None,
            },
            started_at: t("2026-12-20T10:00:00Z"),
        };
        let entry_json = json!({
            "id": uuid(7).to_string(),
            "user": {
                "id": uuid(1).to_string(),
                "username": "peti",
                "display_name": "Peti",
                "avatar": uuid(8).to_string(),
            },
            "game": {
                "game_id": uuid(2).to_string(),
                "name": "Celeste",
                "verified": false,
                "sgdb_id": null,
            },
            "started_at": "2026-12-20T10:00:00.000Z",
        });
        assert_eq!(serde_json::to_value(&entry).unwrap(), entry_json);
        assert_eq!(
            serde_json::from_value::<LivePresence>(entry_json.clone()).unwrap(),
            entry
        );

        let feed = PresenceFeed {
            entries: vec![entry],
        };
        let value = json!({ "entries": [entry_json] });
        assert_eq!(serde_json::to_value(&feed).unwrap(), value);
        assert_eq!(serde_json::from_value::<PresenceFeed>(value).unwrap(), feed);

        let end = PresenceEnd {
            id: uuid(7),
            user_id: uuid(1),
        };
        let value = json!({ "id": uuid(7).to_string(), "user_id": uuid(1).to_string() });
        assert_eq!(serde_json::to_value(end).unwrap(), value);
        assert_eq!(serde_json::from_value::<PresenceEnd>(value).unwrap(), end);

        assert_eq!(
            [
                PRESENCE_EVENT_SNAPSHOT,
                PRESENCE_EVENT_START,
                PRESENCE_EVENT_END
            ],
            ["snapshot", "start", "end"]
        );
    }

    #[test]
    fn check_takes_started_at_from_7_days_ago_to_5_minutes_ahead() {
        let now = t("2026-12-20T12:00:00Z");
        let out_of_range = Err(("started_at", codes::VALIDATION_OUT_OF_RANGE));
        assert_eq!(update("2026-12-20T12:00:00Z").check(now), Ok(()));
        assert_eq!(update("2026-12-20T12:05:00Z").check(now), Ok(()));
        assert_eq!(update("2026-12-20T12:05:00.001Z").check(now), out_of_range);
        assert_eq!(update("2026-12-13T12:00:00Z").check(now), Ok(()));
        assert_eq!(update("2026-12-13T11:59:59.999Z").check(now), out_of_range);
    }
}
