//! The admin catalog merge ([ADR 0082], [ADR 0085]): `GET /api/v1/admin/games` ([`CatalogPage`]),
//! `GET /api/v1/admin/games/{id}/merge-preview?into=` ([`CatalogMergePreview`]) and
//! `POST /api/v1/admin/games/{id}/merge` ([`CatalogMergeRequest`], [`CatalogMergeResult`]). The cookie only, and
//! `catalog.merge`.
//!
//! A merge points the source game (`{id}`) at the target as a redirect, moves its external IDs and user games to the
//! target, and folds a user's user game of the source into the same user's user game of the target when the user has
//! both. The target's user game survives with its display name and retention policies. A fold cannot be undone
//! ([ADR 0081]). A game into itself is `409 catalog.same_game`; a source or target that is merged already is
//! `409 catalog.already_merged`; an unknown game is `404`.
//!
//! [ADR 0081]: ../../../docs/decisions/0081-s3-owner-decisions-the-fold-sgdb-images-profile-pictures-avatars-and-the-audit-log-view.md
//! [ADR 0082]: ../../../docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md
//! [ADR 0085]: ../../../docs/decisions/0085-the-catalog-merge-and-the-fold.md

use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

use crate::WireTime;

/// The most games of one [`CatalogPage`].
pub const CATALOG_PAGE_MAX: u32 = 100;

/// The games of a [`CatalogPage`] when the query has no `limit`.
pub const CATALOG_PAGE_DEFAULT: u32 = 50;

/// One catalog game as the merge page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CatalogGame {
    pub id: Uuid,
    pub name: String,
    pub release_year: Option<i32>,
    /// The SGDB IDs among the game's external IDs, ascending; empty for a game without one. Each at most
    /// [`MAX_SGDB_ID`](crate::MAX_SGDB_ID).
    #[specta(type = Vec<u32>)]
    pub sgdb_ids: Vec<u64>,
    /// Whether the game was checked against SGDB.
    pub verified: bool,
    /// The number of live (not deleted) user games of the game.
    pub user_game_count: u32,
    /// The game that this one was merged into; `null` for a game that was not merged.
    pub merged_into_game_id: Option<Uuid>,
    pub created_at: WireTime,
}

/// The query of `GET /api/v1/admin/games`: ordered by the lower-cased name, then the ID. Every filter is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct CatalogQuery {
    /// Only games whose name contains this text, case ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub q: Option<String>,
    /// `true` lists the merged games too; they are hidden when missing or `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub merged: Option<bool>,
    /// `true` lists only the unverified games.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub unverified: Option<bool>,
    /// The `next_after` of the previous page. Opaque: the client passes it back unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub after: Option<String>,
    /// 1 to [`CATALOG_PAGE_MAX`]; [`CATALOG_PAGE_DEFAULT`] when missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub limit: Option<u32>,
}

/// The answer of `GET /api/v1/admin/games`: keyset paging on the lower-cased name and the ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CatalogPage {
    pub games: Vec<CatalogGame>,
    /// The `after` of the next page; `null` on the last page.
    pub next_after: Option<String>,
}

/// The query of `GET /api/v1/admin/games/{id}/merge-preview`: the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct CatalogMergePreviewQuery {
    pub into: Uuid,
}

/// `POST /api/v1/admin/games/{id}/merge`: merges the game `{id}` into `into_game_id`. The target keeps its own name,
/// release year and verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct CatalogMergeRequest {
    pub into_game_id: Uuid,
}

/// One user who has a user game of both games: the merge folds the two into one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CatalogFold {
    pub user_id: Uuid,
    pub username: String,
    /// The display name of the user game of the target, which survives.
    pub kept_display_name: String,
    /// The display name of the user game of the source, which is folded into it and deleted.
    pub folded_display_name: String,
}

/// The answer of `GET /api/v1/admin/games/{id}/merge-preview?into=`: what the merge would do. It writes nothing. The
/// same errors as the merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CatalogMergePreview {
    /// The source game, `{id}`.
    pub from: CatalogGame,
    /// The target game, `into`.
    pub into: CatalogGame,
    /// The user games of the source that only move to the target: their user has no live user game of the target.
    /// Deleted user games count here too.
    pub user_games_moved: u32,
    /// One entry per user whose two user games are folded, ordered by username.
    pub folds: Vec<CatalogFold>,
}

/// The answer of `POST /api/v1/admin/games/{id}/merge`. The audit entry `catalog.merge` holds the same counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct CatalogMergeResult {
    pub into_game_id: Uuid,
    /// The user games that only moved to the target, deleted ones included.
    pub user_games_moved: u32,
    /// The user games of the source that were folded into a user game of the target, and deleted.
    pub user_games_folded: u32,
    /// The external IDs of the source that moved to the target.
    pub external_ids_moved: u32,
}

#[cfg(test)]
mod tests {
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    use super::*;

    fn uuid(n: u8) -> Uuid {
        Uuid::from_bytes([n; 16])
    }

    fn t(s: &str) -> WireTime {
        s.parse().unwrap()
    }

    fn round_trip<T>(item: &T, value: Value)
    where
        T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(serde_json::to_value(item).unwrap(), value);
        assert_eq!(&serde_json::from_value::<T>(value).unwrap(), item);
    }

    fn game(n: u8, merged_into: Option<Uuid>) -> CatalogGame {
        CatalogGame {
            id: uuid(n),
            name: "Hades".to_owned(),
            release_year: Some(2020),
            sgdb_ids: vec![5_255_016],
            verified: true,
            user_game_count: 3,
            merged_into_game_id: merged_into,
            created_at: t("2026-01-02T03:04:05Z"),
        }
    }

    fn game_json(n: u8, merged_into: Option<Uuid>) -> Value {
        json!({
            "id": uuid(n).to_string(),
            "name": "Hades",
            "release_year": 2020,
            "sgdb_ids": [5_255_016],
            "verified": true,
            "user_game_count": 3,
            "merged_into_game_id": merged_into.map(|id| id.to_string()),
            "created_at": "2026-01-02T03:04:05.000Z",
        })
    }

    #[test]
    fn page_shape_is_pinned() {
        let unverified = CatalogGame {
            id: uuid(3),
            name: "Hades (PC)".to_owned(),
            release_year: None,
            sgdb_ids: vec![],
            verified: false,
            user_game_count: 0,
            merged_into_game_id: Some(uuid(1)),
            created_at: t("2026-01-02T03:04:05Z"),
        };
        let page = CatalogPage {
            games: vec![game(1, None), unverified],
            next_after: Some("cursor".to_owned()),
        };
        let value = json!({
            "games": [
                game_json(1, None),
                {
                    "id": uuid(3).to_string(),
                    "name": "Hades (PC)",
                    "release_year": null,
                    "sgdb_ids": [],
                    "verified": false,
                    "user_game_count": 0,
                    "merged_into_game_id": uuid(1).to_string(),
                    "created_at": "2026-01-02T03:04:05.000Z",
                },
            ],
            "next_after": "cursor",
        });
        round_trip(&page, value);
        round_trip(
            &CatalogPage {
                games: vec![],
                next_after: None,
            },
            json!({ "games": [], "next_after": null }),
        );
    }

    #[test]
    fn query_takes_optional_fields_and_refuses_unknown_ones() {
        let empty: CatalogQuery = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, CatalogQuery::default());
        assert_eq!(serde_json::to_value(&empty).unwrap(), json!({}));
        let query = CatalogQuery {
            q: Some("hades".to_owned()),
            merged: Some(true),
            unverified: Some(false),
            after: Some("cursor".to_owned()),
            limit: Some(CATALOG_PAGE_MAX),
        };
        round_trip(
            &query,
            json!({ "q": "hades", "merged": true, "unverified": false, "after": "cursor", "limit": 100 }),
        );
        assert!(serde_json::from_value::<CatalogQuery>(json!({ "before": "x" })).is_err());
        assert_eq!(CATALOG_PAGE_MAX, 100);
        assert_eq!(CATALOG_PAGE_DEFAULT, 50);

        let preview = CatalogMergePreviewQuery { into: uuid(1) };
        round_trip(&preview, json!({ "into": uuid(1).to_string() }));
        assert!(serde_json::from_value::<CatalogMergePreviewQuery>(json!({})).is_err());
        assert!(
            serde_json::from_value::<CatalogMergePreviewQuery>(
                json!({ "into": uuid(1).to_string(), "x": 1 })
            )
            .is_err()
        );
    }

    #[test]
    fn merge_request_refuses_unknown_fields() {
        let request = CatalogMergeRequest {
            into_game_id: uuid(1),
        };
        round_trip(&request, json!({ "into_game_id": uuid(1).to_string() }));
        assert!(serde_json::from_value::<CatalogMergeRequest>(json!({})).is_err());
        assert!(
            serde_json::from_value::<CatalogMergeRequest>(json!({ "into": uuid(1).to_string() }))
                .is_err()
        );
        assert!(
            serde_json::from_value::<CatalogMergeRequest>(
                json!({ "into_game_id": uuid(1).to_string(), "dry_run": true })
            )
            .is_err()
        );
    }

    #[test]
    fn preview_and_result_shapes_are_pinned() {
        let preview = CatalogMergePreview {
            from: game(2, None),
            into: game(1, None),
            user_games_moved: 2,
            folds: vec![CatalogFold {
                user_id: uuid(9),
                username: "alice".to_owned(),
                kept_display_name: "Hades".to_owned(),
                folded_display_name: "Hades (PC)".to_owned(),
            }],
        };
        let value = json!({
            "from": game_json(2, None),
            "into": game_json(1, None),
            "user_games_moved": 2,
            "folds": [{
                "user_id": uuid(9).to_string(),
                "username": "alice",
                "kept_display_name": "Hades",
                "folded_display_name": "Hades (PC)",
            }],
        });
        round_trip(&preview, value);

        let result = CatalogMergeResult {
            into_game_id: uuid(1),
            user_games_moved: 2,
            user_games_folded: 1,
            external_ids_moved: 3,
        };
        let value = json!({
            "into_game_id": uuid(1).to_string(),
            "user_games_moved": 2,
            "user_games_folded": 1,
            "external_ids_moved": 3,
        });
        round_trip(&result, value);
    }
}
