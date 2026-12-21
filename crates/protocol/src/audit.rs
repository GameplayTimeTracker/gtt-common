//! The audit log view ([ADR 0082], [ADR 0086]): `GET /api/v1/admin/audit` ([`AuditQuery`], [`AuditPage`]) and the
//! CSV export `GET /api/v1/admin/audit/export` ([`AuditExportQuery`]). The cookie only, and `audit.read`.
//!
//! The list is newest first (`created_at`, then `id`, both descending). Every filter is optional, and they combine
//! with "and". A filter that does not parse is `422` with the field's name. The export answers `text/csv` with at most
//! [`AUDIT_EXPORT_MAX_ROWS`] rows, newest first.
//!
//! [ADR 0082]: ../../../docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md
//! [ADR 0086]: ../../../docs/decisions/0086-the-audit-log-view-and-its-csv-export.md

use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

use crate::{WireTime, codes};

/// The entries of an [`AuditPage`] when the query has no `limit`.
pub const AUDIT_PAGE_DEFAULT: u32 = 50;

/// The most entries of one [`AuditPage`].
pub const AUDIT_PAGE_MAX: u32 = 200;

/// The most rows of one CSV export. A larger result needs a narrower filter.
pub const AUDIT_EXPORT_MAX_ROWS: u32 = 100_000;

/// The most [`AuditDetail`]s of one entry; the server drops the rest.
pub const AUDIT_DETAILS_MAX: u32 = 100;

/// The most characters of an [`AuditDetail::value`]; the server cuts a longer value.
pub const AUDIT_DETAIL_VALUE_MAX_CHARS: u32 = 1000;

/// Every action that the server writes, sorted. A server test fails when the code writes an action that this list
/// lacks. The web UI offers the list as a menu.
pub const AUDIT_ACTIONS: [&str; 23] = [
    "catalog.merge",
    "device.code_reuse",
    "device.pair",
    "device.revoke",
    "device.token_replay",
    "device.update",
    "invite.create",
    "invite.revoke",
    "role.set",
    "save.download",
    "save.unlock",
    "settings.registration_mode",
    "user.bootstrap",
    "user.create",
    "user.delete_cancel",
    "user.delete_request",
    "user.disable",
    "user.enable",
    "user.password_reset",
    "user.purge",
    "user.quota",
    "user.register",
    "user.update",
];

/// Every target type that the server writes, sorted. An entry without a target (`settings.registration_mode`) has
/// `target_type: null`.
pub const AUDIT_TARGET_TYPES: [&str; 5] = ["device", "game", "invite", "user", "user_game"];

/// A user named by an entry: the actor, or the target of an entry whose `target_type` is `user`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AuditUser {
    pub id: Uuid,
    /// The current username; `null` for a purged user.
    pub username: Option<String>,
    /// `true` for a purged user (a tombstone): the web UI shows "deleted user" and the ID ([ADR 0056]).
    ///
    /// [ADR 0056]: ../../../docs/decisions/0056-disabled-and-deleted-users.md
    pub deleted: bool,
}

/// One detail of an entry. The server flattens the stored JSON: an object's keys are joined with `.`, an array's
/// items get their index (`roles.0`), and a value is its JSON text (a string without quotes, `null` as `null`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AuditDetail {
    pub key: String,
    /// At most [`AUDIT_DETAIL_VALUE_MAX_CHARS`] characters.
    pub value: String,
}

/// One `audit_log` row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AuditEntry {
    pub id: Uuid,
    pub created_at: WireTime,
    /// One of [`AUDIT_ACTIONS`].
    pub action: String,
    /// `null` for an entry without an actor: the purge, the `reset-password` command.
    pub actor: Option<AuditUser>,
    /// One of [`AUDIT_TARGET_TYPES`]; `null` for an entry without a target.
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    /// The user of a target of type `user`; else `null`.
    pub target_user: Option<AuditUser>,
    /// At most [`AUDIT_DETAILS_MAX`], in the order of the flattened JSON.
    pub details: Vec<AuditDetail>,
    /// The client IP as text; `null` when the server did not know it.
    pub ip: Option<String>,
}

/// The answer of `GET /api/v1/admin/audit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AuditPage {
    pub entries: Vec<AuditEntry>,
    /// The `before` of the next (older) page: the ID of the last entry. `null` on the last page.
    pub next_before: Option<Uuid>,
}

/// The query of `GET /api/v1/admin/audit`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct AuditQuery {
    /// A user ID, or a username compared in its NFKC, lower-cased form. An entry matches when the user is the actor or
    /// the target. An unknown username matches nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub user: Option<String>,
    /// Entries at or after this time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub from: Option<WireTime>,
    /// Entries before this time (not included).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub to: Option<WireTime>,
    /// One of [`AUDIT_ACTIONS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub action: Option<String>,
    /// One of [`AUDIT_TARGET_TYPES`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub target_type: Option<String>,
    /// The `next_before` of the previous page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub before: Option<Uuid>,
    /// 1 to [`AUDIT_PAGE_MAX`]; [`AUDIT_PAGE_DEFAULT`] when missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub limit: Option<u32>,
}

impl AuditQuery {
    /// The range check. `Err` carries the field and the code for the `details` of `validation.failed`:
    /// `("limit", "validation.out_of_range")` for a `limit` outside 1 to [`AUDIT_PAGE_MAX`], and
    /// `("action", "validation.invalid_body")` or `("target_type", "validation.invalid_body")` for a value that is not
    /// in [`AUDIT_ACTIONS`] or [`AUDIT_TARGET_TYPES`].
    pub fn check(&self) -> Result<(), (&'static str, &'static str)> {
        if let Some(limit) = self.limit
            && !(1..=AUDIT_PAGE_MAX).contains(&limit)
        {
            return Err(("limit", codes::VALIDATION_OUT_OF_RANGE));
        }
        check_filters(self.action.as_deref(), self.target_type.as_deref())
    }

    /// The filters without the paging: the query of the export.
    pub fn filters(&self) -> AuditExportQuery {
        AuditExportQuery {
            user: self.user.clone(),
            from: self.from,
            to: self.to,
            action: self.action.clone(),
            target_type: self.target_type.clone(),
        }
    }
}

/// The query of `GET /api/v1/admin/audit/export`: the filters of [`AuditQuery`], without `before` and `limit`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct AuditExportQuery {
    /// As [`AuditQuery::user`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub from: Option<WireTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub to: Option<WireTime>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub target_type: Option<String>,
}

impl AuditExportQuery {
    /// As [`AuditQuery::check`], without the `limit`.
    pub fn check(&self) -> Result<(), (&'static str, &'static str)> {
        check_filters(self.action.as_deref(), self.target_type.as_deref())
    }
}

fn check_filters(
    action: Option<&str>,
    target_type: Option<&str>,
) -> Result<(), (&'static str, &'static str)> {
    if let Some(action) = action
        && !AUDIT_ACTIONS.contains(&action)
    {
        return Err(("action", codes::VALIDATION_INVALID_BODY));
    }
    if let Some(target_type) = target_type
        && !AUDIT_TARGET_TYPES.contains(&target_type)
    {
        return Err(("target_type", codes::VALIDATION_INVALID_BODY));
    }
    Ok(())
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

    #[test]
    fn lists_are_sorted_and_unique() {
        assert!(AUDIT_ACTIONS.windows(2).all(|w| w[0] < w[1]));
        assert!(AUDIT_TARGET_TYPES.windows(2).all(|w| w[0] < w[1]));
        // Each action is `<area>.<verb>` in lower case.
        for action in AUDIT_ACTIONS {
            let (area, verb) = action.split_once('.').unwrap();
            for part in [area, verb] {
                assert!(!part.is_empty(), "{action}");
                assert!(
                    part.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'),
                    "{action}"
                );
            }
        }
        assert!(AUDIT_ACTIONS.contains(&"catalog.merge"));
        assert!(AUDIT_TARGET_TYPES.contains(&"game"));
    }

    #[test]
    fn constants_follow_the_adr() {
        assert_eq!(AUDIT_PAGE_DEFAULT, 50);
        assert_eq!(AUDIT_PAGE_MAX, 200);
        assert_eq!(AUDIT_EXPORT_MAX_ROWS, 100_000);
        assert_eq!(AUDIT_DETAILS_MAX, 100);
        assert_eq!(AUDIT_DETAIL_VALUE_MAX_CHARS, 1000);
    }

    #[test]
    fn shape_is_pinned() {
        let page = AuditPage {
            entries: vec![
                AuditEntry {
                    id: uuid(5),
                    created_at: t("2026-12-21T10:00:00Z"),
                    action: "user.update".to_owned(),
                    actor: Some(AuditUser {
                        id: uuid(1),
                        username: Some("admin".to_owned()),
                        deleted: false,
                    }),
                    target_type: Some("user".to_owned()),
                    target_id: Some(uuid(2)),
                    target_user: Some(AuditUser {
                        id: uuid(2),
                        username: None,
                        deleted: true,
                    }),
                    details: vec![
                        AuditDetail {
                            key: "display_name.before".to_owned(),
                            value: "null".to_owned(),
                        },
                        AuditDetail {
                            key: "display_name.after".to_owned(),
                            value: "Ada".to_owned(),
                        },
                    ],
                    ip: Some("192.0.2.1".to_owned()),
                },
                AuditEntry {
                    id: uuid(4),
                    created_at: t("2026-12-20T10:00:00Z"),
                    action: "settings.registration_mode".to_owned(),
                    actor: None,
                    target_type: None,
                    target_id: None,
                    target_user: None,
                    details: vec![],
                    ip: None,
                },
            ],
            next_before: Some(uuid(4)),
        };
        let value = json!({
            "entries": [
                {
                    "id": uuid(5).to_string(),
                    "created_at": "2026-12-21T10:00:00.000Z",
                    "action": "user.update",
                    "actor": { "id": uuid(1).to_string(), "username": "admin", "deleted": false },
                    "target_type": "user",
                    "target_id": uuid(2).to_string(),
                    "target_user": { "id": uuid(2).to_string(), "username": null, "deleted": true },
                    "details": [
                        { "key": "display_name.before", "value": "null" },
                        { "key": "display_name.after", "value": "Ada" },
                    ],
                    "ip": "192.0.2.1",
                },
                {
                    "id": uuid(4).to_string(),
                    "created_at": "2026-12-20T10:00:00.000Z",
                    "action": "settings.registration_mode",
                    "actor": null,
                    "target_type": null,
                    "target_id": null,
                    "target_user": null,
                    "details": [],
                    "ip": null,
                },
            ],
            "next_before": uuid(4).to_string(),
        });
        assert_eq!(serde_json::to_value(&page).unwrap(), value);
        assert_eq!(serde_json::from_value::<AuditPage>(value).unwrap(), page);

        let last = AuditPage {
            entries: vec![],
            next_before: None,
        };
        let value = json!({ "entries": [], "next_before": null });
        assert_eq!(serde_json::to_value(&last).unwrap(), value);
        assert_eq!(serde_json::from_value::<AuditPage>(value).unwrap(), last);
    }

    #[test]
    fn queries_take_optional_fields_and_refuse_unknown_ones() {
        let empty: AuditQuery = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, AuditQuery::default());
        assert_eq!(serde_json::to_value(&empty).unwrap(), json!({}));
        assert_eq!(empty.check(), Ok(()));

        let query = AuditQuery {
            user: Some("Ada".to_owned()),
            from: Some(t("2026-12-01T00:00:00Z")),
            to: Some(t("2026-12-22T00:00:00Z")),
            action: Some("catalog.merge".to_owned()),
            target_type: Some("game".to_owned()),
            before: Some(uuid(4)),
            limit: Some(AUDIT_PAGE_MAX),
        };
        let value = json!({
            "user": "Ada",
            "from": "2026-12-01T00:00:00.000Z",
            "to": "2026-12-22T00:00:00.000Z",
            "action": "catalog.merge",
            "target_type": "game",
            "before": uuid(4).to_string(),
            "limit": 200,
        });
        assert_eq!(serde_json::to_value(&query).unwrap(), value);
        assert_eq!(serde_json::from_value::<AuditQuery>(value).unwrap(), query);
        assert_eq!(query.check(), Ok(()));
        assert!(serde_json::from_value::<AuditQuery>(json!({ "after": "x" })).is_err());
        assert!(serde_json::from_value::<AuditQuery>(json!({ "from": "yesterday" })).is_err());
        assert!(serde_json::from_value::<AuditQuery>(json!({ "before": "x" })).is_err());

        let export = query.filters();
        let value = json!({
            "user": "Ada",
            "from": "2026-12-01T00:00:00.000Z",
            "to": "2026-12-22T00:00:00.000Z",
            "action": "catalog.merge",
            "target_type": "game",
        });
        assert_eq!(serde_json::to_value(&export).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<AuditExportQuery>(value).unwrap(),
            export
        );
        assert_eq!(export.check(), Ok(()));
        assert!(serde_json::from_value::<AuditExportQuery>(json!({ "limit": 10 })).is_err());
        assert!(
            serde_json::from_value::<AuditExportQuery>(json!({ "before": uuid(4).to_string() }))
                .is_err()
        );
    }

    #[test]
    fn check_refuses_a_bad_limit_action_or_target_type() {
        let with_limit = |limit| AuditQuery {
            limit: Some(limit),
            ..AuditQuery::default()
        };
        let out_of_range = Err(("limit", codes::VALIDATION_OUT_OF_RANGE));
        assert_eq!(with_limit(0).check(), out_of_range);
        assert_eq!(with_limit(1).check(), Ok(()));
        assert_eq!(with_limit(AUDIT_PAGE_MAX).check(), Ok(()));
        assert_eq!(with_limit(AUDIT_PAGE_MAX + 1).check(), out_of_range);

        let with_action = |action: &str| AuditQuery {
            action: Some(action.to_owned()),
            ..AuditQuery::default()
        };
        for action in AUDIT_ACTIONS {
            assert_eq!(with_action(action).check(), Ok(()));
        }
        assert_eq!(
            with_action("user.delete").check(),
            Err(("action", codes::VALIDATION_INVALID_BODY))
        );

        let with_target = |target_type: &str| AuditExportQuery {
            target_type: Some(target_type.to_owned()),
            ..AuditExportQuery::default()
        };
        for target_type in AUDIT_TARGET_TYPES {
            assert_eq!(with_target(target_type).check(), Ok(()));
        }
        assert_eq!(
            with_target("snapshot").check(),
            Err(("target_type", codes::VALIDATION_INVALID_BODY))
        );
    }
}
