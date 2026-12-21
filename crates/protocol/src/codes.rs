//! The error codes of the API as strings, so the server and the desktop compare the same text
//! ([cloud.md § Errors]).
//!
//! An error body is `{ code, message, details? }`. The batch answers carry a code per item instead
//! ([`ResolveResult::Rejected`](crate::ResolveResult::Rejected), [`SessionResult::Rejected`](crate::SessionResult::Rejected)).
//! `cloud-server`'s `ErrorCode` serializes to the same strings.
//!
//! [cloud.md § Errors]: ../../../docs/architecture/cloud.md#errors

// The error codes of a whole request.

pub const NOT_FOUND: &str = "not_found";
pub const INTERNAL: &str = "internal";
pub const RATE_LIMITED: &str = "rate_limited";
pub const CSRF_REJECTED: &str = "csrf.rejected";
pub const REQUEST_TOO_LARGE: &str = "request.too_large";
pub const REQUEST_TIMEOUT: &str = "request.timeout";
/// `416`: a `Range` that does not fit the blob; `Content-Range: bytes */<size>` ([ADR 0063]).
///
/// [ADR 0063]: ../../../docs/decisions/0063-downloads-the-streamed-zip-range-and-headers.md
pub const REQUEST_RANGE_NOT_SATISFIABLE: &str = "request.range_not_satisfiable";
pub const VALIDATION_FAILED: &str = "validation.failed";

pub const AUTH_UNAUTHENTICATED: &str = "auth.unauthenticated";
/// The bearer access token has expired: refresh and retry ([ADR 0043]).
///
/// [ADR 0043]: ../../../docs/decisions/0043-desktop-pairing-oauth-devices-token-rotation-revocation.md
pub const AUTH_TOKEN_EXPIRED: &str = "auth.token_expired";
pub const AUTH_INVALID_CREDENTIALS: &str = "auth.invalid_credentials";
pub const AUTH_PASSWORD_CHANGE_REQUIRED: &str = "auth.password_change_required";
pub const AUTH_FORBIDDEN: &str = "auth.forbidden";
pub const AUTH_BUSY: &str = "auth.busy";

pub const SETUP_INVALID_TOKEN: &str = "setup.invalid_token";
pub const SETUP_ALREADY_DONE: &str = "setup.already_done";
pub const INVITE_INVALID: &str = "invite.invalid";
pub const REGISTRATION_CLOSED: &str = "registration.closed";
pub const USERS_EMAIL_TAKEN: &str = "users.email_taken";
pub const USERS_USERNAME_TAKEN: &str = "users.username_taken";
pub const USERS_LAST_ADMIN: &str = "users.last_admin";
pub const USERS_CANNOT_DISABLE_SELF: &str = "users.cannot_disable_self";
/// `409`: a `PATCH` that enables a user whose deletion is pending ([ADR 0056], [ADR 0072]).
///
/// [ADR 0056]: ../../../docs/decisions/0056-disabled-and-deleted-users.md
/// [ADR 0072]: ../../../docs/decisions/0072-c2-social-wire-types-their-release-and-the-s2-routes.md
pub const USERS_DELETION_PENDING: &str = "users.deletion_pending";
/// `409`: `cancel-deletion` of a user without a pending deletion.
pub const USERS_DELETION_NOT_PENDING: &str = "users.deletion_not_pending";
/// `409`: `cancel-deletion` of a user whose purge is due: the retention period is over, and the purge may already be
/// deleting the files (ADR 0079).
pub const USERS_PURGE_DUE: &str = "users.purge_due";

/// `/oauth/token`: a code that is unknown, used, expired or fails PKCE (400); a refresh token that does not work
/// (401).
pub const OAUTH_INVALID_GRANT: &str = "oauth.invalid_grant";
/// `/oauth/token`: a `client_id` other than [`CLIENT_ID`](crate::CLIENT_ID).
pub const OAUTH_INVALID_CLIENT: &str = "oauth.invalid_client";
/// `/oauth/token`: a `grant_type` other than `authorization_code` or `refresh_token`.
pub const OAUTH_UNSUPPORTED_GRANT_TYPE: &str = "oauth.unsupported_grant_type";

/// A change to a revoked device.
pub const DEVICES_REVOKED: &str = "devices.revoked";
/// `403`: an upload route called by a device without `can_upload` ([ADR 0060]).
///
/// [ADR 0060]: ../../../docs/decisions/0060-save-storage-routes-limits-timeouts-and-error-codes.md
pub const DEVICES_UPLOAD_NOT_ALLOWED: &str = "devices.upload_not_allowed";
/// `403`: a snapshot read or download called by a device without `can_download`.
pub const DEVICES_DOWNLOAD_NOT_ALLOWED: &str = "devices.download_not_allowed";

/// A map call (or a session) for a local game whose mapping is gone; the desktop resolves the game again. From S2 the
/// server sends it as `409` on `PUT /api/v1/presence/{local_game_id}` when the device has no mapping for that game, or
/// the user game is deleted ([ADR 0072]).
///
/// [ADR 0072]: ../../../docs/decisions/0072-c2-social-wire-types-their-release-and-the-s2-routes.md
pub const GAMES_NOT_MAPPED: &str = "games.not_mapped";

/// The SGDB proxy is off.
pub const SGDB_DISABLED: &str = "sgdb.disabled";
/// The global upstream limit would make the request wait over 5 s; `Retry-After`.
pub const SGDB_BUSY: &str = "sgdb.busy";
/// SGDB did not answer, or answered with an error.
pub const SGDB_UPSTREAM_FAILED: &str = "sgdb.upstream_failed";

// Save storage ([ADR 0060] § Error codes). The typed `details` are in [`saves`](crate::saves).
//
// [ADR 0060]: ../../../docs/decisions/0060-save-storage-routes-limits-timeouts-and-error-codes.md

/// `409`: `Upload-Offset` is not the current offset; [`OffsetMismatchDetails`](crate::OffsetMismatchDetails) and
/// the `Upload-Offset` header.
pub const UPLOADS_OFFSET_MISMATCH: &str = "uploads.offset_mismatch";
/// `413`: the chunk would go past the declared size.
pub const UPLOADS_SIZE_EXCEEDED: &str = "uploads.size_exceeded";
/// `422`: the bytes do not hash to the declared SHA-256. The upload is `failed`.
pub const UPLOADS_HASH_MISMATCH: &str = "uploads.hash_mismatch";
/// `409`: the upload is `failed` or `expired`; [`UploadNotOpenDetails`](crate::UploadNotOpenDetails).
pub const UPLOADS_NOT_OPEN: &str = "uploads.not_open";
/// `409`: the user has [`MAX_OPEN_UPLOADS`](crate::MAX_OPEN_UPLOADS) open uploads.
pub const UPLOADS_TOO_MANY_OPEN: &str = "uploads.too_many_open";
/// `422`: the declared size is over `GTT_MAX_BLOB_BYTES`.
pub const UPLOADS_BLOB_TOO_LARGE: &str = "uploads.blob_too_large";
/// `503`: every chunk slot of this replica is in use; `Retry-After: 1`.
pub const UPLOADS_BUSY: &str = "uploads.busy";
/// `415`: a `PATCH` without `Content-Type:` [`UPLOAD_CONTENT_TYPE`](crate::UPLOAD_CONTENT_TYPE).
pub const UPLOADS_CONTENT_TYPE: &str = "uploads.content_type";
/// `412`: a `Tus-Resumable` header other than [`TUS_VERSION`](crate::TUS_VERSION).
pub const UPLOADS_TUS_VERSION: &str = "uploads.tus_version";
/// `403`: the upload would go over the user's quota; [`QuotaExceededDetails`](crate::QuotaExceededDetails).
pub const STORAGE_QUOTA_EXCEEDED: &str = "storage.quota_exceeded";
/// `503`: the data volume has less than `GTT_MIN_FREE_BYTES` free; `Retry-After: 600`.
pub const STORAGE_DISK_FULL: &str = "storage.disk_full";
/// `422`: the commit names hashes that the user has no blob for; [`MissingBlobsDetails`](crate::MissingBlobsDetails).
pub const SNAPSHOTS_MISSING_BLOBS: &str = "snapshots.missing_blobs";
/// `422`: [`InvalidManifestDetails`](crate::InvalidManifestDetails).
pub const SNAPSHOTS_INVALID_MANIFEST: &str = "snapshots.invalid_manifest";
/// `409`: `:undelete` or `:purge` of a live snapshot.
pub const SNAPSHOTS_NOT_IN_TRASH: &str = "snapshots.not_in_trash";
/// `503`: every commit slot of this replica is in use; `Retry-After`.
pub const SNAPSHOTS_BUSY: &str = "snapshots.busy";
/// `403`: an admin save route without a live unlock of that user game ([ADR 0064]).
///
/// [ADR 0064]: ../../../docs/decisions/0064-admin-storage-quotas-and-save-access.md
pub const ADMIN_UNLOCK_REQUIRED: &str = "admin.unlock_required";
/// `422`: the unlock's confirmation string is not `<username>/<game display name>`.
pub const ADMIN_CONFIRMATION_MISMATCH: &str = "admin.confirmation_mismatch";

// Presence ([ADR 0075]).
//
// [ADR 0075]: ../../../docs/decisions/0075-presence-the-sse-feed-and-the-relay-between-replicas.md

/// `503`: the replica holds [`PRESENCE_STREAMS_PER_REPLICA`](crate::PRESENCE_STREAMS_PER_REPLICA) SSE streams;
/// `Retry-After: 30`.
pub const PRESENCE_BUSY: &str = "presence.busy";
/// `409`: a new live session of a user who has [`PRESENCE_MAX_LIVE_PER_USER`](crate::PRESENCE_MAX_LIVE_PER_USER)
/// already.
pub const PRESENCE_TOO_MANY: &str = "presence.too_many";

// Profile pictures and the catalog merge ([ADR 0082]).
//
// [ADR 0082]: ../../../docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md

/// `415`: a `Content-Type` that is not one of [`PICTURE_MIME_TYPES`](crate::PICTURE_MIME_TYPES), or bytes that are
/// not the declared format (an AVIF or GIF, say).
pub const PICTURES_UNSUPPORTED_TYPE: &str = "pictures.unsupported_type";
/// `422`: the image does not decode, a side is over [`PICTURE_MAX_SIDE`](crate::PICTURE_MAX_SIDE) or is 0, the SVG
/// breaks a limit or declares a DOCTYPE, or the conversion took too long.
pub const PICTURES_INVALID: &str = "pictures.invalid";
/// `503`: no conversion slot within 10 s; `Retry-After: 5`.
pub const PICTURES_BUSY: &str = "pictures.busy";
/// `409`: a merge of a catalog game into itself.
pub const CATALOG_SAME_GAME: &str = "catalog.same_game";
/// `409`: the source or the target of a merge was merged already.
pub const CATALOG_ALREADY_MERGED: &str = "catalog.already_merged";

// The codes of one batch item (`games:resolve`, `:map`, `sessions:batch`).

/// SGDB does not know the ID.
pub const GAMES_SGDB_UNKNOWN: &str = "games.sgdb_unknown";
/// An imported offset outside 0 to [`MAX_IMPORTED_OFFSET_SECONDS`](crate::MAX_IMPORTED_OFFSET_SECONDS).
pub const GAMES_OFFSET_OUT_OF_RANGE: &str = "games.offset_out_of_range";
/// `ended_at` is not after `started_at`.
pub const SESSIONS_INVALID_RANGE: &str = "sessions.invalid_range";
/// `ended_at` is more than [`SESSION_FUTURE_SLACK_SECONDS`](crate::SESSION_FUTURE_SLACK_SECONDS) ahead.
pub const SESSIONS_IN_FUTURE: &str = "sessions.in_future";
/// `started_at` is before [`SESSION_MIN_STARTED_AT`](crate::SESSION_MIN_STARTED_AT).
pub const SESSIONS_TOO_OLD: &str = "sessions.too_old";
/// The session is longer than [`SESSION_MAX_SECONDS`](crate::SESSION_MAX_SECONDS).
pub const SESSIONS_TOO_LONG: &str = "sessions.too_long";

// The field codes in the `details` of `validation.failed`, as used from M6 on. Also a batch item code.

pub const VALIDATION_REQUIRED: &str = "validation.required";
/// The body (or a batch item) is not JSON of the expected shape.
pub const VALIDATION_INVALID_BODY: &str = "validation.invalid_body";
pub const VALIDATION_OUT_OF_RANGE: &str = "validation.out_of_range";
/// A `tz` that is not an IANA zone.
pub const VALIDATION_TIME_ZONE_UNKNOWN: &str = "validation.time_zone_unknown";
/// A hash that is not 64 lower-case hex digits ([`Sha256`](crate::Sha256)).
pub const VALIDATION_SHA256_INVALID: &str = "validation.sha256_invalid";
