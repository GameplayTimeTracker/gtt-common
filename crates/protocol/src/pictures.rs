//! Profile pictures ([ADR 0082], [ADR 0083]): `GET /api/v1/me/pictures`, the upload (`POST`, the image as the raw
//! body with its `Content-Type`, an optional crop in the query), the pick (`PUT /api/v1/me/pictures/current`), the
//! removal (`DELETE /api/v1/me/pictures/current`) and the delete of one picture (`DELETE /api/v1/me/pictures/{id}`).
//! Each answers [`ProfilePictures`]. Cookie or bearer; a device needs `can_upload` to change anything.
//!
//! The server converts every input to square WebP files of each [`PictureSize`] and keeps no original
//! ([ADR 0081]). `GET /api/v1/pictures/{picture_id}/{size}` serves one as `image/webp`: the caller's own picture, or
//! with a cookie session the current picture of an active user. Every other case is `404`.
//!
//! [ADR 0081]: ../../../docs/decisions/0081-s3-owner-decisions-the-fold-sgdb-images-profile-pictures-avatars-and-the-audit-log-view.md
//! [ADR 0082]: ../../../docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md
//! [ADR 0083]: ../../../docs/decisions/0083-profile-pictures-files-conversion-history-and-sync.md

use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

use crate::{WireTime, codes};

/// The largest upload body: 10 MiB. A larger body is `413 request.too_large`.
pub const PICTURE_MAX_BYTES: u64 = 10 * 1024 * 1024;

/// The largest SVG upload: 1 MiB. A larger SVG is `422 pictures.invalid`.
pub const PICTURE_SVG_MAX_BYTES: u64 = 1024 * 1024;

/// The longest side of an input, in pixels. A longer side, or a side of 0, is `422 pictures.invalid`.
pub const PICTURE_MAX_SIDE: u32 = 8192;

/// The most pictures that the server keeps of a user, the current one included. An upload when this many are stored
/// first deletes the oldest one that is not current.
pub const PICTURE_HISTORY_MAX: u32 = 5;

/// The accepted `Content-Type`s of an upload (compared by their essence, case ignored). Any other is
/// `415 pictures.unsupported_type`, as are bytes that are not the declared format.
pub const PICTURE_MIME_TYPES: [&str; 4] =
    ["image/jpeg", "image/png", "image/webp", "image/svg+xml"];

/// The answer of every picture route but the image itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ProfilePictures {
    /// The current picture; `null` when the user has none (the web UI shows the initials).
    pub current: Option<Uuid>,
    /// The time of the last change of `current`, by the server's clock: an upload, a pick or a removal. `null` when
    /// the picture never changed. The desktop compares it with its own time of change (last write wins).
    pub updated_at: Option<WireTime>,
    /// The history, newest first: at most [`PICTURE_HISTORY_MAX`], the current one included.
    pub pictures: Vec<ProfilePicture>,
}

/// One picture of the history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ProfilePicture {
    pub id: Uuid,
    pub created_at: WireTime,
}

/// `PUT /api/v1/me/pictures/current`: a picture of the history becomes current. An unknown picture is `404`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct PictureSelect {
    pub picture_id: Uuid,
}

/// The crop square of an upload, in pixels of the image as it is shown: after the EXIF orientation, and for an SVG in
/// its intrinsic size. A square that reaches past the image is moved into it and shrunk to fit, not refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct PictureCrop {
    /// The left edge.
    pub x: u32,
    /// The top edge.
    pub y: u32,
    /// The side of the square; at least 1.
    pub size: u32,
}

impl PictureCrop {
    /// The check of the crop. `Err` carries the field and the code for the `details` of `validation.failed`:
    /// `("crop", "validation.invalid_body")` for a `size` of 0.
    pub fn check(&self) -> Result<(), (&'static str, &'static str)> {
        if self.size == 0 {
            return Err(("crop", codes::VALIDATION_INVALID_BODY));
        }
        Ok(())
    }
}

/// The query of `POST /api/v1/me/pictures`: all three of `x`, `y` and `size`, or none (the centred square). Use
/// [`PictureCropQuery::crop`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct PictureCropQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub x: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub y: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub size: Option<u32>,
}

impl PictureCropQuery {
    /// The crop: `None` without one. `Err(("crop", "validation.invalid_body"))` when only some of the three are given
    /// or `size` is 0.
    pub fn crop(&self) -> Result<Option<PictureCrop>, (&'static str, &'static str)> {
        match (self.x, self.y, self.size) {
            (None, None, None) => Ok(None),
            (Some(x), Some(y), Some(size)) => {
                let crop = PictureCrop { x, y, size };
                crop.check()?;
                Ok(Some(crop))
            }
            _ => Err(("crop", codes::VALIDATION_INVALID_BODY)),
        }
    }
}

impl From<Option<PictureCrop>> for PictureCropQuery {
    fn from(crop: Option<PictureCrop>) -> Self {
        Self {
            x: crop.map(|c| c.x),
            y: crop.map(|c| c.y),
            size: crop.map(|c| c.size),
        }
    }
}

/// A stored size of a picture: a square of this many pixels. The `{size}` path segment of the image route is the
/// number (`64`); any other segment is `404`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type,
)]
pub enum PictureSize {
    /// The web UI's smallest avatar: 32 CSS pixels on a high-density screen.
    #[serde(rename = "64")]
    Px64,
    #[serde(rename = "128")]
    Px128,
    #[serde(rename = "256")]
    Px256,
    /// The largest size, which the desktop downloads.
    #[serde(rename = "512")]
    Px512,
}

impl PictureSize {
    /// Every size, smallest first.
    pub const ALL: [Self; 4] = [Self::Px64, Self::Px128, Self::Px256, Self::Px512];

    /// The side in pixels.
    pub fn as_px(self) -> u32 {
        match self {
            Self::Px64 => 64,
            Self::Px128 => 128,
            Self::Px256 => 256,
            Self::Px512 => 512,
        }
    }

    /// The path segment: `64`, `128`, `256` or `512`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Px64 => "64",
            Self::Px128 => "128",
            Self::Px256 => "256",
            Self::Px512 => "512",
        }
    }

    /// Parses [`PictureSize::as_str`]'s output, and nothing else (no `064`, no `+64`).
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.as_str() == value)
    }

    /// The size of `px` pixels, if it is one.
    pub fn from_px(px: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.as_px() == px)
    }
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
    fn constants_follow_the_adr() {
        assert_eq!(PICTURE_MAX_BYTES, 10_485_760);
        assert_eq!(PICTURE_SVG_MAX_BYTES, 1_048_576);
        assert_eq!(PICTURE_MAX_SIDE, 8192);
        assert_eq!(PICTURE_HISTORY_MAX, 5);
        assert_eq!(
            PICTURE_MIME_TYPES,
            ["image/jpeg", "image/png", "image/webp", "image/svg+xml"]
        );
    }

    #[test]
    fn shape_is_pinned() {
        let pictures = ProfilePictures {
            current: Some(uuid(2)),
            updated_at: Some(t("2026-12-21T10:00:00Z")),
            pictures: vec![
                ProfilePicture {
                    id: uuid(2),
                    created_at: t("2026-12-21T10:00:00Z"),
                },
                ProfilePicture {
                    id: uuid(1),
                    created_at: t("2026-12-20T10:00:00Z"),
                },
            ],
        };
        let value = json!({
            "current": uuid(2).to_string(),
            "updated_at": "2026-12-21T10:00:00.000Z",
            "pictures": [
                { "id": uuid(2).to_string(), "created_at": "2026-12-21T10:00:00.000Z" },
                { "id": uuid(1).to_string(), "created_at": "2026-12-20T10:00:00.000Z" },
            ],
        });
        assert_eq!(serde_json::to_value(&pictures).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<ProfilePictures>(value).unwrap(),
            pictures
        );

        // No picture: the fields are sent as `null`, not left out.
        let none = ProfilePictures {
            current: None,
            updated_at: None,
            pictures: vec![],
        };
        let value = json!({ "current": null, "updated_at": null, "pictures": [] });
        assert_eq!(serde_json::to_value(&none).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<ProfilePictures>(value).unwrap(),
            none
        );
    }

    #[test]
    fn select_refuses_unknown_fields() {
        let select = PictureSelect {
            picture_id: uuid(3),
        };
        let value = json!({ "picture_id": uuid(3).to_string() });
        assert_eq!(serde_json::to_value(select).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<PictureSelect>(value).unwrap(),
            select
        );
        assert!(serde_json::from_value::<PictureSelect>(json!({})).is_err());
        assert!(
            serde_json::from_value::<PictureSelect>(
                json!({ "picture_id": uuid(3).to_string(), "x": 1 })
            )
            .is_err()
        );
    }

    #[test]
    fn crop_takes_all_three_or_none() {
        let crop = PictureCrop {
            x: 10,
            y: 20,
            size: 300,
        };
        let value = json!({ "x": 10, "y": 20, "size": 300 });
        assert_eq!(serde_json::to_value(crop).unwrap(), value);
        assert_eq!(
            serde_json::from_value::<PictureCrop>(value.clone()).unwrap(),
            crop
        );
        assert!(serde_json::from_value::<PictureCrop>(json!({ "x": 10, "y": 20 })).is_err());
        assert!(
            serde_json::from_value::<PictureCrop>(json!({ "x": 1, "y": 2, "size": 3, "z": 4 }))
                .is_err()
        );

        let query: PictureCropQuery = serde_json::from_value(value).unwrap();
        assert_eq!(query.crop(), Ok(Some(crop)));
        assert_eq!(PictureCropQuery::from(Some(crop)), query);

        let empty: PictureCropQuery = serde_json::from_value(json!({})).unwrap();
        assert_eq!(empty, PictureCropQuery::default());
        assert_eq!(serde_json::to_value(empty).unwrap(), json!({}));
        assert_eq!(empty.crop(), Ok(None));
        assert_eq!(PictureCropQuery::from(None), empty);

        let invalid = Err(("crop", codes::VALIDATION_INVALID_BODY));
        for partial in [
            json!({ "x": 0 }),
            json!({ "x": 0, "y": 0 }),
            json!({ "size": 64 }),
            json!({ "y": 0, "size": 64 }),
        ] {
            let query: PictureCropQuery = serde_json::from_value(partial.clone()).unwrap();
            assert_eq!(query.crop(), invalid, "{partial}");
        }
        let zero: PictureCropQuery =
            serde_json::from_value(json!({ "x": 0, "y": 0, "size": 0 })).unwrap();
        assert_eq!(zero.crop(), invalid);
        assert!(serde_json::from_value::<PictureCropQuery>(json!({ "x": 0, "w": 1 })).is_err());
        assert!(serde_json::from_value::<PictureCropQuery>(json!({ "x": -1 })).is_err());
    }

    #[test]
    fn sizes_parse_from_their_path_segment() {
        assert_eq!(
            PictureSize::ALL.map(PictureSize::as_px),
            [64, 128, 256, 512]
        );
        for size in PictureSize::ALL {
            assert_eq!(PictureSize::parse(size.as_str()), Some(size));
            assert_eq!(PictureSize::from_px(size.as_px()), Some(size));
            assert_eq!(size.as_str(), size.as_px().to_string());
            assert_eq!(serde_json::to_value(size).unwrap(), json!(size.as_str()));
            assert_eq!(
                serde_json::from_value::<PictureSize>(json!(size.as_str())).unwrap(),
                size
            );
        }
        for bad in ["", "32", "064", "+64", "64.0", "1024", "px64", "Px64"] {
            assert_eq!(PictureSize::parse(bad), None, "{bad}");
        }
        assert_eq!(PictureSize::from_px(0), None);
        assert_eq!(PictureSize::from_px(1024), None);
    }
}
