//! Privacy settings and the private session: `GET` and `PATCH /api/v1/me/privacy`, with the cookie or a bearer token
//! ([ADR 0072]).
//!
//! The user is private at time `t` when `default_visibility` is `private` or a private session runs at `t`. The server
//! records every private span and stores a session as `public` only when no span overlaps it ([ADR 0073]).
//!
//! [ADR 0072]: ../../../docs/decisions/0072-c2-social-wire-types-their-release-and-the-s2-routes.md
//! [ADR 0073]: ../../../docs/decisions/0073-effective-visibility-the-private-session-and-private-mode-periods.md

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Visibility, WireTime, codes};

/// The shortest timed private session, in hours.
pub const PRIVATE_SESSION_MIN_HOURS: u32 = 1;

/// The longest timed private session, in hours: 7 days.
pub const PRIVATE_SESSION_MAX_HOURS: u32 = 168;

/// The private session as the server stores it, tagged by `mode`. A timed session whose end has passed reads as
/// `off`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PrivateSession {
    /// No private session.
    Off,
    /// On until the user turns it off.
    On,
    /// On until `until`, by the server's clock.
    Until { until: WireTime },
}

/// The private session that a [`PrivacyUpdate`] sets, tagged by `mode`. Turning one on while one runs replaces it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum PrivateSessionRequest {
    /// Turns the private session off. A struct variant without fields, so that `deny_unknown_fields` refuses extra
    /// fields here too; a unit variant of an internally tagged enum would accept them.
    Off {},
    /// On until turned off. A struct variant for the same reason.
    On {},
    /// On for [`PRIVATE_SESSION_MIN_HOURS`] to [`PRIVATE_SESSION_MAX_HOURS`] hours from the server's clock. A duration
    /// instead of an end time keeps a wrong client clock out of it.
    For { hours: u32 },
}

/// The answer of `GET` and `PATCH /api/v1/me/privacy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct PrivacySettings {
    pub default_visibility: Visibility,
    pub private_session: PrivateSession,
    /// `private` when `default_visibility` is `private` or a private session is on; else `public`.
    pub effective_visibility: Visibility,
}

/// `PATCH /api/v1/me/privacy`: a missing field stays as it is. The answer is the [`PrivacySettings`] after the
/// change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct PrivacyUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub default_visibility: Option<Visibility>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub private_session: Option<PrivateSessionRequest>,
}

impl PrivacyUpdate {
    /// The range check. `Err` carries the field and the code for the `details` of `validation.failed`:
    /// `("private_session.hours", "validation.out_of_range")` for `hours` outside [`PRIVATE_SESSION_MIN_HOURS`] to
    /// [`PRIVATE_SESSION_MAX_HOURS`].
    pub fn check(&self) -> Result<(), (&'static str, &'static str)> {
        if let Some(PrivateSessionRequest::For { hours }) = self.private_session
            && !(PRIVATE_SESSION_MIN_HOURS..=PRIVATE_SESSION_MAX_HOURS).contains(&hours)
        {
            return Err(("private_session.hours", codes::VALIDATION_OUT_OF_RANGE));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn private_sessions_are_tagged_by_mode() {
        let until: WireTime = "2026-12-20T18:00:00Z".parse().unwrap();
        for (session, value) in [
            (PrivateSession::Off, json!({ "mode": "off" })),
            (PrivateSession::On, json!({ "mode": "on" })),
            (
                PrivateSession::Until { until },
                json!({ "mode": "until", "until": "2026-12-20T18:00:00.000Z" }),
            ),
        ] {
            assert_eq!(serde_json::to_value(session).unwrap(), value);
            assert_eq!(
                serde_json::from_value::<PrivateSession>(value).unwrap(),
                session
            );
        }
    }

    #[test]
    fn private_session_requests_are_tagged_by_mode() {
        for (request, value) in [
            (PrivateSessionRequest::Off {}, json!({ "mode": "off" })),
            (PrivateSessionRequest::On {}, json!({ "mode": "on" })),
            (
                PrivateSessionRequest::For { hours: 4 },
                json!({ "mode": "for", "hours": 4 }),
            ),
        ] {
            assert_eq!(serde_json::to_value(request).unwrap(), value);
            assert_eq!(
                serde_json::from_value::<PrivateSessionRequest>(value).unwrap(),
                request
            );
        }
        // An end time is an answer, not a request.
        assert!(
            serde_json::from_value::<PrivateSessionRequest>(
                json!({ "mode": "until", "until": "2026-12-20T18:00:00.000Z" })
            )
            .is_err()
        );
        assert!(serde_json::from_value::<PrivateSessionRequest>(json!({ "mode": "for" })).is_err());
        assert!(
            serde_json::from_value::<PrivateSessionRequest>(
                json!({ "mode": "for", "hours": 4, "minutes": 30 })
            )
            .is_err()
        );
    }

    #[test]
    fn settings_have_the_documented_shape() {
        let settings = PrivacySettings {
            default_visibility: Visibility::Public,
            private_session: PrivateSession::On,
            effective_visibility: Visibility::Private,
        };
        let value = json!({
            "default_visibility": "public",
            "private_session": { "mode": "on" },
            "effective_visibility": "private",
        });
        assert_eq!(serde_json::to_value(settings).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<PrivacySettings>(value).unwrap(),
            settings
        );
    }

    #[test]
    fn updates_take_either_field_and_refuse_unknown_ones() {
        let empty: PrivacyUpdate = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, PrivacyUpdate::default());
        assert_eq!(serde_json::to_value(empty).unwrap(), json!({}));

        let value = json!({ "private_session": { "mode": "for", "hours": 4 } });
        let update = PrivacyUpdate {
            default_visibility: None,
            private_session: Some(PrivateSessionRequest::For { hours: 4 }),
        };
        assert_eq!(serde_json::to_value(update).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<PrivacyUpdate>(value).unwrap(),
            update
        );

        let value =
            json!({ "default_visibility": "private", "private_session": { "mode": "off" } });
        let update = PrivacyUpdate {
            default_visibility: Some(Visibility::Private),
            private_session: Some(PrivateSessionRequest::Off {}),
        };
        assert_eq!(serde_json::to_value(update).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<PrivacyUpdate>(value).unwrap(),
            update
        );

        assert!(
            serde_json::from_value::<PrivacyUpdate>(json!({ "private_mode_until": null })).is_err()
        );
        // Every mode refuses a field it does not have (ADR 0079).
        for request in [
            json!({ "mode": "off", "x": 1 }),
            json!({ "mode": "on", "x": 1 }),
            json!({ "mode": "for", "hours": 4, "x": 1 }),
        ] {
            assert!(
                serde_json::from_value::<PrivateSessionRequest>(request.clone()).is_err(),
                "{request}"
            );
        }
    }

    #[test]
    fn check_refuses_hours_outside_the_range() {
        let with_hours = |hours| PrivacyUpdate {
            default_visibility: None,
            private_session: Some(PrivateSessionRequest::For { hours }),
        };
        let out_of_range = Err(("private_session.hours", codes::VALIDATION_OUT_OF_RANGE));
        assert_eq!(with_hours(0).check(), out_of_range);
        assert_eq!(with_hours(PRIVATE_SESSION_MIN_HOURS).check(), Ok(()));
        assert_eq!(with_hours(PRIVATE_SESSION_MAX_HOURS).check(), Ok(()));
        assert_eq!(
            with_hours(PRIVATE_SESSION_MAX_HOURS + 1).check(),
            out_of_range
        );
        assert_eq!(with_hours(u32::MAX).check(), out_of_range);
        assert_eq!(PrivacyUpdate::default().check(), Ok(()));
        let on = PrivacyUpdate {
            default_visibility: Some(Visibility::Public),
            private_session: Some(PrivateSessionRequest::On {}),
        };
        assert_eq!(on.check(), Ok(()));
    }
}
