//! The SGDB proxy's answers: `GET /api/v1/sgdb/search?term=` (a list) and `GET /api/v1/sgdb/games/{sgdb_id}`
//! ([ADR 0046]); from S3 the asset list `GET /api/v1/sgdb/games/{sgdb_id}/assets?kind=` ([`SgdbAssets`]), one image
//! `GET /api/v1/sgdb/games/{sgdb_id}/assets/{asset_id}/image`, and the best image of a kind
//! `GET /api/v1/sgdb/games/{sgdb_id}/image?kind=` ([ADR 0082], [ADR 0084]). Cookie or bearer.
//!
//! An image is served as fetched: PNG, JPEG or WebP with its exact `Content-Type`. The server never takes an image URL
//! from a client, and never sends one ([ADR 0081]).
//!
//! [ADR 0046]: ../../../docs/decisions/0046-sgdb-proxy-search-and-game-lookup-in-m6.md
//! [ADR 0081]: ../../../docs/decisions/0081-s3-owner-decisions-the-fold-sgdb-images-profile-pictures-avatars-and-the-audit-log-view.md
//! [ADR 0082]: ../../../docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md
//! [ADR 0084]: ../../../docs/decisions/0084-sgdb-asset-and-image-routes-the-image-cache-and-the-admin-status.md

use serde::{Deserialize, Serialize};
use specta::Type;

/// The most characters of a search term, after trim.
pub const SGDB_TERM_MAX_CHARS: usize = 100;

/// One SteamGridDB game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SgdbGame {
    /// The SGDB game ID. At most [`MAX_SGDB_ID`](crate::MAX_SGDB_ID).
    #[specta(type = u32)]
    pub id: u64,
    pub name: String,
    pub release_year: Option<i32>,
    /// SGDB's own `verified` flag for the game.
    pub verified: bool,
}

/// The kind of an SGDB asset. `grid` is not a kind ([ADR 0082]).
///
/// [ADR 0082]: ../../../docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "lowercase")]
pub enum SgdbAssetKind {
    /// A square game icon. An icon in ICO format is left out of every list.
    Icon,
    /// A wide banner image.
    Hero,
}

impl SgdbAssetKind {
    /// The value as sent: `icon` or `hero`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Icon => "icon",
            Self::Hero => "hero",
        }
    }

    /// Parses [`SgdbAssetKind::as_str`]'s output.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "icon" => Some(Self::Icon),
            "hero" => Some(Self::Hero),
            _ => None,
        }
    }
}

/// The query of the asset list and of the best-image route: `?kind=icon` or `?kind=hero`. A missing or other kind
/// is `422` with `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct SgdbAssetQuery {
    pub kind: SgdbAssetKind,
}

/// One SGDB asset of a game. The image is `GET /api/v1/sgdb/games/{sgdb_id}/assets/{id}/image`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SgdbAsset {
    /// The SGDB asset ID. At most [`MAX_SGDB_ID`](crate::MAX_SGDB_ID).
    #[specta(type = u32)]
    pub id: u64,
    pub kind: SgdbAssetKind,
    /// In pixels, as SGDB reports them.
    pub width: u32,
    pub height: u32,
    /// `image/png`, `image/jpeg` or `image/webp`, as SGDB reports the format. The image route's `Content-Type` comes
    /// from the bytes.
    pub mime: String,
}

/// The answer of `GET /api/v1/sgdb/games/{sgdb_id}/assets?kind=`: the assets of one kind, in SGDB's order. An unknown
/// game is `404`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SgdbAssets {
    pub assets: Vec<SgdbAsset>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn shape_is_pinned() {
        let game = SgdbGame {
            id: 5_255_016,
            name: "Hades".to_owned(),
            release_year: Some(2020),
            verified: true,
        };
        let value =
            json!({ "id": 5_255_016, "name": "Hades", "release_year": 2020, "verified": true });
        assert_eq!(serde_json::to_value(&game).unwrap(), value);
        assert_eq!(serde_json::from_value::<SgdbGame>(value).unwrap(), game);
    }

    #[test]
    fn asset_kinds_round_trip_as_lower_case_strings() {
        for (kind, text) in [(SgdbAssetKind::Icon, "icon"), (SgdbAssetKind::Hero, "hero")] {
            assert_eq!(kind.as_str(), text);
            assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
            assert_eq!(
                serde_json::from_value::<SgdbAssetKind>(json!(text)).unwrap(),
                kind
            );
            assert_eq!(SgdbAssetKind::parse(text), Some(kind));
        }
        for bad in ["grid", "logo", "Icon", ""] {
            assert_eq!(SgdbAssetKind::parse(bad), None, "{bad}");
            assert!(serde_json::from_value::<SgdbAssetKind>(json!(bad)).is_err());
        }

        let query = SgdbAssetQuery {
            kind: SgdbAssetKind::Hero,
        };
        let value = json!({ "kind": "hero" });
        assert_eq!(serde_json::to_value(query).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<SgdbAssetQuery>(value).unwrap(),
            query
        );
        assert!(serde_json::from_value::<SgdbAssetQuery>(json!({})).is_err());
        assert!(serde_json::from_value::<SgdbAssetQuery>(json!({ "kind": "grid" })).is_err());
        assert!(
            serde_json::from_value::<SgdbAssetQuery>(json!({ "kind": "icon", "term": "x" }))
                .is_err()
        );
    }

    #[test]
    fn assets_shape_is_pinned() {
        let assets = SgdbAssets {
            assets: vec![SgdbAsset {
                id: 31_337,
                kind: SgdbAssetKind::Icon,
                width: 256,
                height: 256,
                mime: "image/png".to_owned(),
            }],
        };
        let value = json!({
            "assets": [{
                "id": 31_337,
                "kind": "icon",
                "width": 256,
                "height": 256,
                "mime": "image/png",
            }],
        });
        assert_eq!(serde_json::to_value(&assets).unwrap(), value);
        assert_eq!(serde_json::from_value::<SgdbAssets>(value).unwrap(), assets);
    }
}
