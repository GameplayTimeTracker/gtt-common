//! Save storage: uploads, snapshots, the trash, retention and the user's storage use ([ADR 0059] to [ADR 0062]).
//!
//! The types follow the route table of [ADR 0060]. The rules that the server and the desktop must apply alike are
//! pure functions here, with their tests ([ADR 0059] § Shared rules as code): [`validate_snapshot_path`],
//! [`check_manifest`] and [`snapshots_to_expire`].
//!
//! Byte sizes and offsets are `u64` in Rust and `number` in TypeScript ([ADR 0059] § Sizes), like the SGDB ID: every
//! size the server accepts is below 2^53. Each such field overrides its TypeScript type.
//!
//! [ADR 0059]: ../../../docs/decisions/0059-save-sync-wire-types-their-release-and-the-save-storage-flag.md
//! [ADR 0060]: ../../../docs/decisions/0060-save-storage-routes-limits-timeouts-and-error-codes.md
//! [ADR 0061]: ../../../docs/decisions/0061-uploads-the-blob-store-and-quotas.md
//! [ADR 0062]: ../../../docs/decisions/0062-snapshots-retention-trash-and-blob-gc.md

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use specta::{Type, Types, datatype::DataType};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::{SESSION_FUTURE_SLACK_SECONDS, SESSION_MIN_STARTED_AT, WireTime};

// ---------------------------------------------------------------------------------------------------------------------
// Limits
// ---------------------------------------------------------------------------------------------------------------------

/// The `chunk_size` of a created upload: 4 MiB. A `PATCH` may send any length from 0 to this ([ADR 0060]
/// § Timeouts).
///
/// [ADR 0060]: ../../../docs/decisions/0060-save-storage-routes-limits-timeouts-and-error-codes.md
pub const UPLOAD_CHUNK_SIZE: u64 = 4 * 1024 * 1024;

/// The most hashes of one [`BlobsCheckRequest`].
pub const BLOBS_CHECK_MAX_HASHES: usize = 1000;

/// The most files of one snapshot manifest. More is `snapshots.invalid_manifest` with `too_many_files`.
pub const MANIFEST_MAX_FILES: usize = 100_000;

/// The longest snapshot path, in bytes of UTF-8.
pub const SNAPSHOT_PATH_MAX_BYTES: usize = 1024;

/// The most open uploads of one user. One more is `uploads.too_many_open`.
pub const MAX_OPEN_UPLOADS: u32 = 8;

/// The most snapshots of one [`SnapshotListPage`].
pub const SNAPSHOT_LIST_MAX_LIMIT: u32 = 200;

/// The page size of the snapshot list when the query has no `limit`.
pub const SNAPSHOT_LIST_DEFAULT_LIMIT: u32 = 50;

/// The smallest `keep_last` of a [`RetentionPolicy`].
pub const RETENTION_KEEP_LAST_MIN: u32 = 1;
/// The largest `keep_last` of a [`RetentionPolicy`].
pub const RETENTION_KEEP_LAST_MAX: u32 = 1000;
/// The smallest `keep_days` of a [`RetentionPolicy`].
pub const RETENTION_KEEP_DAYS_MIN: u32 = 1;
/// The largest `keep_days` of a [`RetentionPolicy`]: about 10 years.
pub const RETENTION_KEEP_DAYS_MAX: u32 = 3650;

/// How far a snapshot's `created_at` may be ahead of the server's clock: 5 minutes, as for sessions. More is
/// `created_at_in_future`.
pub const SNAPSHOT_FUTURE_SLACK_SECONDS: u32 = SESSION_FUTURE_SLACK_SECONDS;

/// The earliest snapshot `created_at`: `2000-01-01T00:00:00.000Z`, as for sessions. Earlier is
/// `created_at_too_old`.
pub const SNAPSHOT_MIN_CREATED_AT: WireTime = SESSION_MIN_STARTED_AT;

// ---------------------------------------------------------------------------------------------------------------------
// tus headers ([ADR 0061] § Expiry and the tus headers)
// ---------------------------------------------------------------------------------------------------------------------

/// The header of a `PATCH` (the offset of its chunk) and of the `204` and `HEAD` answers (the current offset).
pub const UPLOAD_OFFSET_HEADER: &str = "Upload-Offset";
/// The header of the `HEAD` answer: the declared size.
pub const UPLOAD_LENGTH_HEADER: &str = "Upload-Length";
/// The tus version header. The server sends it on the upload routes; a request may leave it out.
pub const TUS_RESUMABLE_HEADER: &str = "Tus-Resumable";
/// The only tus version: [`TUS_RESUMABLE_HEADER`] with another value is `uploads.tus_version`.
pub const TUS_VERSION: &str = "1.0.0";
/// The `Content-Type` of a `PATCH`. Another one is `uploads.content_type`.
pub const UPLOAD_CONTENT_TYPE: &str = "application/offset+octet-stream";

// ---------------------------------------------------------------------------------------------------------------------
// Sha256
// ---------------------------------------------------------------------------------------------------------------------

/// A SHA-256 as exactly 64 lower-case hex digits. Anything else (upper case included) does not parse, and a request
/// that holds one fails to deserialize; the server reports it as `validation.sha256_invalid`. The TypeScript type is
/// `string`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256(String);

/// Why a text is not a [`Sha256`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sha256Error;

impl fmt::Display for Sha256Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not 64 lower-case hex digits")
    }
}

impl std::error::Error for Sha256Error {}

impl Sha256 {
    /// Parses 64 lower-case hex digits.
    pub fn parse(value: &str) -> Result<Self, Sha256Error> {
        if Self::is_valid(value) {
            Ok(Self(value.to_owned()))
        } else {
            Err(Sha256Error)
        }
    }

    fn is_valid(value: &str) -> bool {
        value.len() == 64
            && value
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    /// The hash of a finished digest, in lower-case hex.
    pub fn from_bytes(digest: [u8; 32]) -> Self {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut text = String::with_capacity(64);
        for byte in digest {
            text.push(char::from(HEX[usize::from(byte >> 4)]));
            text.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        Self(text)
    }

    /// The 64 lower-case hex digits.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Sha256 {
    type Error = Sha256Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if Self::is_valid(&value) {
            Ok(Self(value))
        } else {
            Err(Sha256Error)
        }
    }
}

impl From<Sha256> for String {
    fn from(value: Sha256) -> Self {
        value.0
    }
}

impl FromStr for Sha256 {
    type Err = Sha256Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for Sha256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Type for Sha256 {
    fn definition(types: &mut Types) -> DataType {
        String::definition(types)
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Uploads ([ADR 0061])
// ---------------------------------------------------------------------------------------------------------------------

/// `POST /api/v1/uploads` (bearer, `can_upload`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct UploadCreateRequest {
    pub sha256: Sha256,
    /// The size in bytes. Over `GTT_MAX_BLOB_BYTES` is `uploads.blob_too_large`; 0 is stored at once (`exists`).
    #[specta(type = u32)]
    pub size: u64,
}

/// The answer of `POST /api/v1/uploads`, tagged by `status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum UploadCreateResponse {
    /// `200`: the user has a blob with this hash (or the size was 0). No bytes move.
    Exists { blob_id: Uuid },
    /// `201`: a new upload, or the user's open upload with the same hash and size, at its current offset.
    Created {
        upload_id: Uuid,
        #[specta(type = u32)]
        offset: u64,
        /// [`UPLOAD_CHUNK_SIZE`]: the most bytes of one `PATCH`.
        #[specta(type = u32)]
        chunk_size: u64,
        /// 24 hours after the upload was created, whatever its progress.
        expires_at: WireTime,
    },
}

/// The answer of `POST /api/v1/uploads/{id}/complete`; idempotent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct UploadCompleteResponse {
    pub blob_id: Uuid,
}

/// The state of an upload (`upload_sessions.status`). Only `open` uploads take chunks and count against the quota.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum UploadStatus {
    Open,
    Completed,
    /// The bytes did not hash to the declared SHA-256, or the quota was exceeded at completion.
    Failed,
    /// Past `expires_at`.
    Expired,
}

impl UploadStatus {
    /// The value as stored and sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Expired => "expired",
        }
    }

    /// Parses [`UploadStatus::as_str`]'s output.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "open" => Some(Self::Open),
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            "expired" => Some(Self::Expired),
            _ => None,
        }
    }
}

/// `POST /api/v1/blobs:check` (bearer, `can_upload`): at most [`BLOBS_CHECK_MAX_HASHES`] hashes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct BlobsCheckRequest {
    pub hashes: Vec<Sha256>,
}

/// The answer of `blobs:check`: the hashes that the user has no blob for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct BlobsCheckResponse {
    pub missing: Vec<Sha256>,
}

// ---------------------------------------------------------------------------------------------------------------------
// Snapshots ([ADR 0062])
// ---------------------------------------------------------------------------------------------------------------------

/// What made a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum SnapshotTrigger {
    /// After a play session.
    Auto,
    /// The user asked for it.
    Manual,
    /// Before a local restore.
    PreRestore,
    /// Before a restore from the cloud.
    CloudRestore,
}

/// The retention policy that covers a trigger ([desktop.md § Retention]).
///
/// [desktop.md § Retention]: ../../../docs/architecture/desktop.md#retention
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RetentionClass {
    /// [`GameRetention::auto`].
    Auto,
    /// [`GameRetention::manual`].
    Manual,
}

impl SnapshotTrigger {
    /// The value as stored and sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Manual => "manual",
            Self::PreRestore => "pre_restore",
            Self::CloudRestore => "cloud_restore",
        }
    }

    /// Parses [`SnapshotTrigger::as_str`]'s output.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "manual" => Some(Self::Manual),
            "pre_restore" => Some(Self::PreRestore),
            "cloud_restore" => Some(Self::CloudRestore),
            _ => None,
        }
    }

    /// `auto` is under the auto policy; `manual`, `pre_restore` and `cloud_restore` under the manual one.
    pub fn retention_class(self) -> RetentionClass {
        match self {
            Self::Auto => RetentionClass::Auto,
            Self::Manual | Self::PreRestore | Self::CloudRestore => RetentionClass::Manual,
        }
    }
}

/// One file of a [`SnapshotCommitRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct SnapshotFile {
    /// Relative to the save folder; see [`validate_snapshot_path`].
    pub path: String,
    pub sha256: Sha256,
    /// Must be the size of the user's blob with this hash (`size_mismatch`).
    #[specta(type = u32)]
    pub size: u64,
    pub mtime: WireTime,
}

/// `POST /api/v1/user-games/{id}/snapshots` (bearer, `can_upload`): `201` and the [`Snapshot`], or `200` and the
/// stored one for a retry. The server runs [`check_manifest`] before any write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct SnapshotCommitRequest {
    /// The idempotency key, per device.
    pub client_snapshot_id: Uuid,
    /// The desktop's time of the snapshot. Retention compares this time with the server's clock.
    pub created_at: WireTime,
    pub trigger: SnapshotTrigger,
    /// At most [`MANIFEST_MAX_FILES`]. Empty is valid: an empty save folder is a state the desktop can restore.
    pub files: Vec<SnapshotFile>,
}

/// One snapshot, without its files: in lists, the trash, and the commit and undelete answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct Snapshot {
    pub id: Uuid,
    pub user_game_id: Uuid,
    /// The device that committed it; `null` once the device row is gone.
    pub device_id: Option<Uuid>,
    /// The device's name; `null` once the device row is gone.
    pub device_name: Option<String>,
    pub trigger: SnapshotTrigger,
    pub file_count: u32,
    /// The sum of the file sizes, in bytes.
    #[specta(type = u32)]
    pub total_size: u64,
    /// The client's time of the snapshot (`client_created_at`).
    pub created_at: WireTime,
    /// When the server stored it.
    pub uploaded_at: WireTime,
    /// When it moved to the trash; `null` for a live snapshot.
    pub deleted_at: Option<WireTime>,
    /// Brought back from the trash: retention never expires it ([ADR 0062] § The trash).
    ///
    /// [ADR 0062]: ../../../docs/decisions/0062-snapshots-retention-trash-and-blob-gc.md
    pub kept: bool,
}

/// One file of a [`SnapshotManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SnapshotManifestFile {
    pub path: String,
    pub sha256: Sha256,
    #[specta(type = u32)]
    pub size: u64,
    pub mtime: WireTime,
    /// For `GET /api/v1/blobs/{id}`.
    pub blob_id: Uuid,
}

/// `GET /api/v1/snapshots/{id}`: the snapshot and its files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SnapshotManifest {
    pub snapshot: Snapshot,
    pub files: Vec<SnapshotManifestFile>,
}

/// The query of `GET /api/v1/user-games/{id}/snapshots`: the live snapshots, newest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct SnapshotListQuery {
    /// The `next_before` of the previous page. Opaque: the client passes it back unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub before: Option<String>,
    /// 1 to [`SNAPSHOT_LIST_MAX_LIMIT`]; [`SNAPSHOT_LIST_DEFAULT_LIMIT`] when missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub limit: Option<u32>,
}

/// The answer of `GET /api/v1/user-games/{id}/snapshots`: keyset paging, as for sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SnapshotListPage {
    pub snapshots: Vec<Snapshot>,
    /// The `before` of the next (older) page; `null` on the last page.
    pub next_before: Option<String>,
}

/// One snapshot in the trash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TrashedSnapshot {
    pub snapshot: Snapshot,
    /// The display name of the snapshot's user game.
    pub game_display_name: String,
    /// When the purge job deletes it for good: `deleted_at` plus `GTT_TRASH_RETENTION_DAYS`.
    pub purge_at: WireTime,
}

/// The query of `GET /api/v1/snapshots/trash`: the user's trash, one page at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct TrashListQuery {
    /// The `next_before` of the previous page. Opaque: the client passes it back unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub before: Option<String>,
    /// 1 to [`SNAPSHOT_LIST_MAX_LIMIT`]; [`SNAPSHOT_LIST_DEFAULT_LIMIT`] when missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub limit: Option<u32>,
}

/// `GET /api/v1/snapshots/trash` (cookie): one page of the snapshots in the user's trash ([`TrashListQuery`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct TrashList {
    pub snapshots: Vec<TrashedSnapshot>,
    /// The `before` of the next page; absent on the last page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub next_before: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------------
// Retention
// ---------------------------------------------------------------------------------------------------------------------

/// How a policy joins its two limits. With one limit or none, the rule has no effect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum RetentionRule {
    /// Kept when among the newest N **and** newer than X days.
    And,
    /// Kept when among the newest N **or** newer than X days.
    #[default]
    Or,
}

impl RetentionRule {
    /// The value as stored and sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::And => "and",
            Self::Or => "or",
        }
    }

    /// Parses [`RetentionRule::as_str`]'s output.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "and" => Some(Self::And),
            "or" => Some(Self::Or),
            _ => None,
        }
    }
}

/// One retention policy ([desktop.md § Retention]): "keep the newest N snapshots and/or the snapshots newer than X
/// days". `null` is no such limit; with neither limit, the policy expires nothing.
///
/// It refuses unknown fields: it is sent in requests (`games:resolve`, `:map`, the retention update), and only the
/// web UI reads it in answers.
///
/// [desktop.md § Retention]: ../../../docs/architecture/desktop.md#retention
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct RetentionPolicy {
    /// [`RETENTION_KEEP_LAST_MIN`] to [`RETENTION_KEEP_LAST_MAX`].
    pub keep_last: Option<u32>,
    /// [`RETENTION_KEEP_DAYS_MIN`] to [`RETENTION_KEEP_DAYS_MAX`].
    pub keep_days: Option<u32>,
    pub rule: RetentionRule,
}

impl RetentionPolicy {
    /// No limits: keeps every snapshot.
    pub const KEEP_ALL: Self = Self {
        keep_last: None,
        keep_days: None,
        rule: RetentionRule::Or,
    };

    /// The range checks. `Err` names the field that is out of range (`keep_last` or `keep_days`), for the
    /// `validation.out_of_range` field code.
    pub fn check(&self) -> Result<(), &'static str> {
        if self
            .keep_last
            .is_some_and(|n| !(RETENTION_KEEP_LAST_MIN..=RETENTION_KEEP_LAST_MAX).contains(&n))
        {
            return Err("keep_last");
        }
        if self
            .keep_days
            .is_some_and(|d| !(RETENTION_KEEP_DAYS_MIN..=RETENTION_KEEP_DAYS_MAX).contains(&d))
        {
            return Err("keep_days");
        }
        Ok(())
    }

    /// Whether the snapshot at `rank` (0 is the newest under this policy) is kept.
    fn keeps(&self, rank: usize, created_at: WireTime, now: WireTime) -> bool {
        let in_last = self
            .keep_last
            .map(|n| u64::try_from(rank).unwrap_or(u64::MAX) < u64::from(n));
        // A `created_at` in the future is newer than any limit.
        let in_days = self.keep_days.map(|days| {
            created_at.unix_ms() > now.unix_ms().saturating_sub(i64::from(days) * DAY_MS)
        });
        match (in_last, in_days) {
            (None, None) => true,
            (Some(kept), None) | (None, Some(kept)) => kept,
            (Some(last), Some(days)) => match self.rule {
                RetentionRule::Or => last || days,
                RetentionRule::And => last && days,
            },
        }
    }
}

/// The two retention policies of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct GameRetention {
    /// Covers `auto` snapshots.
    pub auto: RetentionPolicy,
    /// Covers `manual`, `pre_restore` and `cloud_restore` snapshots.
    pub manual: RetentionPolicy,
}

impl Default for GameRetention {
    /// The column defaults of `user_games`, and the desktop's defaults: auto keeps the snapshots newer than 30 days,
    /// manual keeps everything.
    fn default() -> Self {
        Self {
            auto: RetentionPolicy {
                keep_last: None,
                keep_days: Some(30),
                rule: RetentionRule::Or,
            },
            manual: RetentionPolicy::KEEP_ALL,
        }
    }
}

impl GameRetention {
    /// The range checks of both policies. `Err` names the field: `auto.keep_last`, `manual.keep_days`, …
    pub fn check(&self) -> Result<(), &'static str> {
        self.auto.check().map_err(|field| match field {
            "keep_last" => "auto.keep_last",
            _ => "auto.keep_days",
        })?;
        self.manual.check().map_err(|field| match field {
            "keep_last" => "manual.keep_last",
            _ => "manual.keep_days",
        })
    }

    /// The policy that covers a trigger.
    pub fn policy_for(&self, trigger: SnapshotTrigger) -> &RetentionPolicy {
        match trigger.retention_class() {
            RetentionClass::Auto => &self.auto,
            RetentionClass::Manual => &self.manual,
        }
    }
}

/// `PUT /api/v1/user-games/{id}/retention` (cookie). `GET` on the same path answers a [`GameRetention`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct RetentionUpdateRequest {
    pub auto: RetentionPolicy,
    pub manual: RetentionPolicy,
    /// Saves nothing; the answer's `trashed` is how many snapshots the new policies would move to the trash.
    #[serde(default)]
    pub dry_run: bool,
}

impl RetentionUpdateRequest {
    /// The two policies.
    pub fn retention(&self) -> GameRetention {
        GameRetention {
            auto: self.auto,
            manual: self.manual,
        }
    }
}

/// The answer of the retention update.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct RetentionUpdateResponse {
    /// The saved policies; for a dry run, the policies of the request.
    pub retention: GameRetention,
    /// The snapshots moved to the trash by the retention run after the save; for a dry run, the number it would
    /// move.
    pub trashed: u32,
}

/// One day in milliseconds.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// What retention knows of one live snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionCandidate {
    pub id: Uuid,
    pub trigger: SnapshotTrigger,
    /// The client's time of the snapshot.
    pub created_at: WireTime,
    /// [`Snapshot::kept`].
    pub kept: bool,
}

/// The IDs of the live snapshots of **one game** that the two policies expire, newest first ([desktop.md
/// § Retention], [ADR 0062] § Retention). The same decision as the desktop's:
///
/// - The auto policy covers `auto`; the manual policy `manual`, `pre_restore` and `cloud_restore`.
/// - "Newest N" counts the snapshots of the policy by `created_at`, ties broken by ID (the larger ID is the newer
///   one, as `ORDER BY created_at DESC, id DESC`).
/// - "Newer than X days" compares `created_at` with `now` − X × 24 h; exactly X days old is not newer. A future
///   `created_at` counts as new.
/// - One limit: the rule has no effect. No limit: the policy expires nothing.
/// - The newest snapshot of the game, of any trigger, never expires.
///
/// And, on the server only so far: a `kept` snapshot never expires. It still takes its place among the newest N of
/// its policy, so keeping one old snapshot does not make retention keep one more of the others.
///
/// `snapshots` must hold only live snapshots (not those in the trash), in any order.
///
/// [desktop.md § Retention]: ../../../docs/architecture/desktop.md#retention
/// [ADR 0062]: ../../../docs/decisions/0062-snapshots-retention-trash-and-blob-gc.md
pub fn snapshots_to_expire(
    snapshots: &[RetentionCandidate],
    retention: &GameRetention,
    now: WireTime,
) -> Vec<Uuid> {
    let mut sorted: Vec<&RetentionCandidate> = snapshots.iter().collect();
    sorted.sort_by_key(|s| std::cmp::Reverse((s.created_at, s.id)));
    let newest = sorted.first().map(|s| s.id);
    let (mut auto_rank, mut manual_rank) = (0_usize, 0_usize);
    let mut expired = Vec::new();
    for snapshot in sorted {
        let rank = match snapshot.trigger.retention_class() {
            RetentionClass::Auto => &mut auto_rank,
            RetentionClass::Manual => &mut manual_rank,
        };
        let this_rank = *rank;
        *rank += 1;
        let policy = retention.policy_for(snapshot.trigger);
        if Some(snapshot.id) != newest
            && !snapshot.kept
            && !policy.keeps(this_rank, snapshot.created_at, now)
        {
            expired.push(snapshot.id);
        }
    }
    expired
}

// ---------------------------------------------------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------------------------------------------------

/// `GET /api/v1/me/storage` (either): the user's own use and quota, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct StorageUsage {
    /// The user's stored blobs, those of snapshots in the trash included.
    #[specta(type = u32)]
    pub used_bytes: u64,
    /// The declared sizes of the user's open uploads.
    #[specta(type = u32)]
    pub reserved_bytes: u64,
    /// `null` is unlimited.
    #[specta(type = Option<u32>)]
    pub quota_bytes: Option<u64>,
}

// ---------------------------------------------------------------------------------------------------------------------
// Error details ([ADR 0060] § Error codes)
// ---------------------------------------------------------------------------------------------------------------------

/// The `details` of `uploads.offset_mismatch`: the current offset (also in the `Upload-Offset` header).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct OffsetMismatchDetails {
    #[specta(type = u32)]
    pub offset: u64,
}

/// The `details` of `uploads.not_open`: `failed` or `expired`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct UploadNotOpenDetails {
    pub status: UploadStatus,
}

/// The `details` of `storage.quota_exceeded`, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct QuotaExceededDetails {
    #[specta(type = u32)]
    pub quota_bytes: u64,
    #[specta(type = u32)]
    pub used_bytes: u64,
    #[specta(type = u32)]
    pub reserved_bytes: u64,
}

/// The `details` of `snapshots.missing_blobs`: every missing hash once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct MissingBlobsDetails {
    pub missing: Vec<Sha256>,
}

/// Why a manifest was refused: the `reason` of [`InvalidManifestDetails`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ManifestProblem {
    /// More than [`MANIFEST_MAX_FILES`] files.
    TooManyFiles,
    /// A path breaks [`validate_snapshot_path`].
    PathInvalid,
    /// Two paths are equal or differ only in case or Unicode normalization, or a file's path is a folder of another
    /// file's path.
    PathConflict,
    /// A size other than the blob's. Only the server checks it: it needs the blobs.
    SizeMismatch,
    /// `created_at` more than [`SNAPSHOT_FUTURE_SLACK_SECONDS`] ahead of the server's clock.
    CreatedAtInFuture,
    /// `created_at` before [`SNAPSHOT_MIN_CREATED_AT`].
    CreatedAtTooOld,
}

impl ManifestProblem {
    /// The value as sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TooManyFiles => "too_many_files",
            Self::PathInvalid => "path_invalid",
            Self::PathConflict => "path_conflict",
            Self::SizeMismatch => "size_mismatch",
            Self::CreatedAtInFuture => "created_at_in_future",
            Self::CreatedAtTooOld => "created_at_too_old",
        }
    }

    /// Parses [`ManifestProblem::as_str`]'s output.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "too_many_files" => Some(Self::TooManyFiles),
            "path_invalid" => Some(Self::PathInvalid),
            "path_conflict" => Some(Self::PathConflict),
            "size_mismatch" => Some(Self::SizeMismatch),
            "created_at_in_future" => Some(Self::CreatedAtInFuture),
            "created_at_too_old" => Some(Self::CreatedAtTooOld),
            _ => None,
        }
    }
}

/// The `details` of `snapshots.invalid_manifest`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct InvalidManifestDetails {
    pub reason: ManifestProblem,
    /// The index in `files` of the first bad file; absent for `too_many_files` and the `created_at` reasons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[specta(optional)]
    pub index: Option<u32>,
}

// ---------------------------------------------------------------------------------------------------------------------
// Path rules ([cloud.md § Snapshots])
// ---------------------------------------------------------------------------------------------------------------------

/// Why a snapshot path breaks the rules of [`validate_snapshot_path`].
///
/// Non-exhaustive since 0.2.1, which added [`PathProblem::LookAlikeTraversal`]: a `match` needs a `_` arm. 0.2.2
/// added [`PathProblem::ReservedCharacter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PathProblem {
    /// The path is empty.
    Empty,
    /// More than [`SNAPSHOT_PATH_MAX_BYTES`] bytes.
    TooLong,
    /// It starts with `/`.
    Absolute,
    /// It holds NUL or another control character.
    Control,
    /// It holds a `\`.
    Backslash,
    /// It holds a `:` (a drive prefix, or an alternate data stream on Windows).
    Colon,
    /// It holds one of `< > " | ? *`, which Windows cannot store in a name.
    ReservedCharacter,
    /// Two `/` in a row, or a `/` at the end.
    EmptySegment,
    /// A segment is `.` or `..`.
    DotSegment,
    /// A segment ends in a dot or a space.
    TrailingDotOrSpace,
    /// A segment is a Windows device name, with or without an extension.
    DeviceName,
    /// A segment that a Windows "best-fit" conversion turns into a `.` or `..` component, a `:`, or a leading
    /// separator; see [`validate_snapshot_path`].
    LookAlikeTraversal,
}

impl PathProblem {
    /// The name of the problem in snake case, as in `reserved_character`. For logs and skip reasons; it is not on
    /// the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::TooLong => "too_long",
            Self::Absolute => "absolute",
            Self::Control => "control",
            Self::Backslash => "backslash",
            Self::Colon => "colon",
            Self::ReservedCharacter => "reserved_character",
            Self::EmptySegment => "empty_segment",
            Self::DotSegment => "dot_segment",
            Self::TrailingDotOrSpace => "trailing_dot_or_space",
            Self::DeviceName => "device_name",
            Self::LookAlikeTraversal => "look_alike_traversal",
        }
    }
}

/// The look-alikes of `/`, `\`, `.` and `:` that Windows' "best-fit" mapping turns into the ASCII character when a
/// program converts a name to an ANSI code page (the "WorstFit" research, DEVCORE, 2025). An extractor that
/// does so writes `a／..／b` as `a/../b`.
const BEST_FIT_LOOK_ALIKES: &[(char, char)] = &[
    ('\u{ff0f}', '/'),  // FULLWIDTH SOLIDUS
    ('\u{2044}', '/'),  // FRACTION SLASH
    ('\u{2215}', '/'),  // DIVISION SLASH
    ('\u{ff3c}', '\\'), // FULLWIDTH REVERSE SOLIDUS
    ('\u{2216}', '\\'), // SET MINUS
    ('\u{29f5}', '\\'), // REVERSE SOLIDUS OPERATOR
    ('\u{fe68}', '\\'), // SMALL REVERSE SOLIDUS
    ('\u{ff0e}', '.'),  // FULLWIDTH FULL STOP
    ('\u{2024}', '.'),  // ONE DOT LEADER
    ('\u{ff1a}', ':'),  // FULLWIDTH COLON
    ('\u{a789}', ':'),  // MODIFIER LETTER COLON
];

/// The ASCII character that best-fit mapping turns a look-alike into, if `c` is one of [`BEST_FIT_LOOK_ALIKES`].
fn best_fit(c: char) -> Option<char> {
    BEST_FIT_LOOK_ALIKES
        .iter()
        .find(|&&(look_alike, _)| look_alike == c)
        .map(|&(_, ascii)| ascii)
}

/// The Windows device names without a number, in upper case. `CONIN$` and `CONOUT$` are devices on current Windows
/// too; cloud.md does not list them, but a snapshot that holds one cannot restore on Windows, which is what the rule
/// is for.
const DEVICE_NAMES: &[&str] = &["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

/// The characters besides `\`, `:` and the control characters that Windows cannot store in a name.
const RESERVED_CHARACTERS: [char; 6] = ['<', '>', '"', '|', '?', '*'];

/// Checks one snapshot path with the shared rules ([cloud.md § Snapshots]). A snapshot must restore on Windows, so
/// the rules are Windows' on every platform. A valid path:
///
/// - is not empty, and is at most [`SNAPSHOT_PATH_MAX_BYTES`] bytes long
/// - is relative (does not start with `/`) and uses only `/` as the separator
/// - holds no NUL or other control character (Unicode `Cc`: `U+0000`–`U+001F`, `U+007F`–`U+009F`), no `\` and no `:`
/// - holds none of `< > " | ? *`, which Windows cannot store in a name. cloud.md does not list them; a snapshot that
///   holds one cannot restore on Windows ([ADR 0067]).
/// - has no empty segment (`a//b`, `a/`)
/// - has no `.` or `..` segment. cloud.md names only `..`; a lone `.` is refused too: it names no file, and it ends
///   in a dot, which the next rule refuses anyway.
/// - has no segment that ends in a dot or a space
/// - has no segment that is a Windows device name: `CON`, `PRN`, `AUX`, `NUL`, `COM0`–`COM9`, `LPT0`–`LPT9`, and
///   also `CONIN$`, `CONOUT$` and `COM`/`LPT` with the superscript digits `¹ ² ³`, which Windows reads as devices
///   too. cloud.md does not list `COM0`, `LPT0`, `CONIN$` and `CONOUT$`; Microsoft lists them as reserved. A segment
///   is a device name when the part before its first dot, without trailing spaces, is one, in any ASCII case: `con`,
///   `Aux.txt`, `COM1 .log`, `lpt¹.x`.
///
/// - has no segment that best-fit mapping turns into a traversal ([`PathProblem::LookAlikeTraversal`]). Some
///   Windows extractors convert names to the ANSI code page with "best-fit" mapping ("WorstFit"), which turns
///   look-alikes into ASCII: `／` (U+FF0F), `⁄` (U+2044) and `∕` (U+2215) into `/`; `＼` (U+FF3C), `∖` (U+2216),
///   `⧵` (U+29F5) and `﹨` (U+FE68) into `\`; `．` (U+FF0E) and `․` (U+2024) into `.`; `：` (U+FF1A) and `꞉`
///   (U+A789) into `:`. Japanese names use the full-width slashes, so the characters themselves are allowed. The
///   rule maps each segment, splits the result on `/` and `\`, and refuses the segment when a component is `.` or
///   `..`, when the result holds a `:`, or when it starts with `/` or `\`: `．．`, `a／..／b` and `ａ：b` are refused,
///   `セーブ／1.sav` and `x＼y` pass.
///
/// The server and the desktop apply these rules alike, and the desktop has no path rules of its own ([ADR 0067]).
///
/// [cloud.md § Snapshots]: ../../../docs/architecture/cloud.md#snapshots
/// [ADR 0067]: ../../../docs/decisions/0067-d1-cloud-backups-switches-existing-snapshots-shared-rules-and-cloud-restore.md
///
/// # Errors
///
/// The first rule that the path breaks, in the order of [`PathProblem`].
pub fn validate_snapshot_path(path: &str) -> Result<(), PathProblem> {
    if path.is_empty() {
        return Err(PathProblem::Empty);
    }
    if path.len() > SNAPSHOT_PATH_MAX_BYTES {
        return Err(PathProblem::TooLong);
    }
    if path.starts_with('/') {
        return Err(PathProblem::Absolute);
    }
    if path.chars().any(char::is_control) {
        return Err(PathProblem::Control);
    }
    if path.contains('\\') {
        return Err(PathProblem::Backslash);
    }
    if path.contains(':') {
        return Err(PathProblem::Colon);
    }
    if path.contains(RESERVED_CHARACTERS) {
        return Err(PathProblem::ReservedCharacter);
    }
    for segment in path.split('/') {
        check_segment(segment)?;
    }
    Ok(())
}

fn check_segment(segment: &str) -> Result<(), PathProblem> {
    if segment.is_empty() {
        return Err(PathProblem::EmptySegment);
    }
    if segment == "." || segment == ".." {
        return Err(PathProblem::DotSegment);
    }
    if matches!(segment.as_bytes().last(), Some(b'.' | b' ')) {
        return Err(PathProblem::TrailingDotOrSpace);
    }
    if is_device_name(segment) {
        return Err(PathProblem::DeviceName);
    }
    if is_look_alike_traversal(segment) {
        return Err(PathProblem::LookAlikeTraversal);
    }
    Ok(())
}

/// Whether best-fit mapping turns the segment into a `.` or `..` component, a `:` or a leading separator. The
/// segment holds no ASCII `/`, `\` or `:` (the earlier rules refuse them), so only the look-alikes can make one.
fn is_look_alike_traversal(segment: &str) -> bool {
    // Every look-alike is outside ASCII.
    if segment.is_ascii() || !segment.chars().any(|c| best_fit(c).is_some()) {
        return false;
    }
    let mapped: String = segment.chars().map(|c| best_fit(c).unwrap_or(c)).collect();
    mapped.contains(':')
        || mapped.starts_with(['/', '\\'])
        || mapped
            .split(['/', '\\'])
            .any(|component| component == "." || component == "..")
}

/// Whether Windows reads the segment as a device: the part before the first dot, without trailing spaces, is a
/// device name in any ASCII case.
fn is_device_name(segment: &str) -> bool {
    // On bytes, without allocating: a manifest has up to 100 000 paths of up to 512 segments each. The non-ASCII
    // bytes of a superscript digit compare as they are, as with `to_ascii_uppercase`.
    let bytes = segment.as_bytes();
    let mut base = match bytes.iter().position(|&b| b == b'.') {
        Some(dot) => &bytes[..dot],
        None => bytes,
    };
    while let [rest @ .., b' '] = base {
        base = rest;
    }
    // The device names are 3 (`CON`) to 7 (`CONOUT$`) bytes long.
    if !(3..=7).contains(&base.len()) {
        return false;
    }
    let mut upper = [0_u8; 7];
    let upper = &mut upper[..base.len()];
    upper.copy_from_slice(base);
    upper.make_ascii_uppercase();
    let upper: &[u8] = upper;
    if DEVICE_NAMES.iter().any(|name| name.as_bytes() == upper) {
        return true;
    }
    let numbered = upper
        .strip_prefix(b"COM")
        .or_else(|| upper.strip_prefix(b"LPT"));
    // COM0 to COM9 and LPT0 to LPT9, and the superscript digits ¹, ² and ³ that Windows reads as 1, 2 and 3.
    numbered.is_some_and(|digit| {
        matches!(
            digit,
            [b'0'..=b'9'] | [0xc2, 0xb9] | [0xc2, 0xb2] | [0xc2, 0xb3]
        )
    })
}

/// The manifest checks that need no blobs, in this order: the file count, `created_at` (at most
/// [`SNAPSHOT_FUTURE_SLACK_SECONDS`] ahead of `now`, not before [`SNAPSHOT_MIN_CREATED_AT`]), then each file in
/// order: its path ([`validate_snapshot_path`]), then whether it conflicts with an earlier path. The `index` is
/// that of the first bad file: of two conflicting files, the later one in `files`.
///
/// Two paths conflict when they are equal after folding, because the snapshot must restore on Windows, whose names
/// ignore case, and on macOS, whose names ignore Unicode normalization; or when one path, folded, is a folder of
/// the other (`save` and `Save/slot1`), because no file system holds a file and a folder of one name. The folding
/// is canonical decomposition (NFD), then Rust's full Unicode lower-casing ([`str::to_lowercase`]), as the
/// desktop's, then composition (NFC): `é` (U+00E9) and `e` + U+0301 are one name. Windows folds case with its own
/// upper-case table, one character at a time; lower-casing treats a few more pairs as equal (`ß` and `ẞ`, `k` and
/// the Kelvin sign), which only refuses manifests that a real save folder does not produce.
///
/// The check takes O(total path bytes) memory and O(n log n) comparisons: it sorts the folded paths, so a path's
/// folders come right before it.
///
/// `size_mismatch` needs the blobs: only the server checks it, after this.
///
/// # Errors
///
/// The first problem, with the index of the bad file where there is one.
pub fn check_manifest(
    created_at: WireTime,
    files: &[SnapshotFile],
    now: WireTime,
) -> Result<(), InvalidManifestDetails> {
    let fail = |reason, index: Option<usize>| InvalidManifestDetails {
        reason,
        // Below MANIFEST_MAX_FILES here, so it fits.
        index: index.map(|i| u32::try_from(i).unwrap_or(u32::MAX)),
    };
    if files.len() > MANIFEST_MAX_FILES {
        return Err(fail(ManifestProblem::TooManyFiles, None));
    }
    let slack_ms = i64::from(SNAPSHOT_FUTURE_SLACK_SECONDS) * 1000;
    if created_at.unix_ms() > now.unix_ms().saturating_add(slack_ms) {
        return Err(fail(ManifestProblem::CreatedAtInFuture, None));
    }
    if created_at < SNAPSHOT_MIN_CREATED_AT {
        return Err(fail(ManifestProblem::CreatedAtTooOld, None));
    }

    // Every file before the first invalid path is valid; a conflict among them comes first, as it is at a smaller
    // index. Conflicts with or after the invalid path do not matter.
    let invalid = files
        .iter()
        .position(|file| validate_snapshot_path(&file.path).is_err());
    let valid = &files[..invalid.unwrap_or(files.len())];
    if let Some(index) = first_conflict(valid) {
        return Err(fail(ManifestProblem::PathConflict, Some(index)));
    }
    match invalid {
        Some(index) => Err(fail(ManifestProblem::PathInvalid, Some(index))),
        None => Ok(()),
    }
}

/// The folded form of a valid path that [`check_manifest`] compares: canonical decomposition (NFD), Rust's full
/// lower-casing ([`str::to_lowercase`]), then composition (NFC). The `/` stay. Folding adds no `/`.
///
/// Two valid paths conflict exactly when their keys are equal, or when one key followed by `/` is a prefix of the
/// other (a folder of it): `Save` and `save/slot1` conflict, `save` and `save-2/x` do not. A caller that keeps
/// the files that do not clash, such as the desktop's walk, compares these keys; [`check_manifest`] reports only
/// the first conflict.
///
/// The result for a path that [`validate_snapshot_path`] refuses has no meaning.
pub fn path_conflict_key(path: &str) -> String {
    if path.is_ascii() {
        // NFD and NFC leave ASCII alone; its full lower-casing is the ASCII one.
        path.to_ascii_lowercase()
    } else {
        let lower = path.nfd().collect::<String>().to_lowercase();
        lower.nfc().collect()
    }
}

/// The [`path_conflict_key`] as bytes, with each `/` replaced by NUL. A valid path holds no NUL, and folding adds no
/// `/` or NUL, so NUL marks the separators only; being the smallest byte, it sorts every `K/…` right after `K` and
/// before every `K-…` or `K.…`.
fn folded_key(path: &str) -> Vec<u8> {
    let mut key = path_conflict_key(path).into_bytes();
    for byte in &mut key {
        if *byte == b'/' {
            *byte = 0;
        }
    }
    key
}

/// Whether `folder` is `key` or one of its folders. Both are [`folded_key`]s.
fn is_self_or_folder(folder: &[u8], key: &[u8]) -> bool {
    key.strip_prefix(folder)
        .is_some_and(|rest| rest.first().is_none_or(|&byte| byte == 0))
}

/// The index of the first file (of valid paths) that conflicts with an earlier one, or `None`.
///
/// Two files conflict when one's key is the other's key or one of its folders, and the answer is the smallest
/// later index of a conflicting pair. The keys are sorted by (key, index): then the files whose key is `K` or under
/// `K/` form one run, right after `K` itself, because NUL (the separator in the key) is the smallest byte. One pass
/// keeps a stack of the files whose keys are the current key or its folders, each with the smallest index of the
/// stack up to it. A file's partners that sort before it are exactly the stack after popping the entries that are
/// not its own key or folder: an entry is popped only by a key outside its run, and a run is contiguous. Every pair
/// is seen once, at the file that sorts later, where the smallest index of the stack gives its best pair. Each file
/// is pushed and popped once.
fn first_conflict(files: &[SnapshotFile]) -> Option<usize> {
    let keys: Vec<Vec<u8>> = files.iter().map(|file| folded_key(&file.path)).collect();
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_unstable_by(|&a, &b| keys[a].cmp(&keys[b]).then(a.cmp(&b)));

    // (the file, the smallest file index of the stack up to this entry)
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut first: Option<usize> = None;
    for index in order {
        let key = &keys[index];
        while stack
            .last()
            .is_some_and(|&(top, _)| !is_self_or_folder(&keys[top], key))
        {
            stack.pop();
        }
        let smallest = match stack.last() {
            Some(&(_, smallest)) => {
                let later = smallest.max(index);
                first = Some(first.map_or(later, |f| f.min(later)));
                smallest.min(index)
            }
            None => index,
        };
        stack.push((index, smallest));
    }
    first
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

    fn hash(c: char) -> Sha256 {
        Sha256::parse(&c.to_string().repeat(64)).unwrap()
    }

    #[track_caller]
    fn round_trip<T>(value: &T, json: Value)
    where
        T: Serialize + for<'de> Deserialize<'de> + PartialEq + fmt::Debug,
    {
        assert_eq!(serde_json::to_value(value).unwrap(), json);
        assert_eq!(&serde_json::from_value::<T>(json).unwrap(), value);
    }

    // --- Sha256 ---

    #[test]
    fn sha256_takes_only_64_lower_case_hex_digits() {
        let text = "0123456789abcdef".repeat(4);
        let h = Sha256::parse(&text).unwrap();
        assert_eq!(h.as_str(), text);
        assert_eq!(h.to_string(), text);
        assert_eq!(text.parse::<Sha256>(), Ok(h.clone()));
        assert_eq!(serde_json::to_value(&h).unwrap(), json!(text));
        assert_eq!(serde_json::from_value::<Sha256>(json!(text)).unwrap(), h);

        for bad in [
            String::new(),
            "a".repeat(63),
            "a".repeat(65),
            "A".repeat(64),
            format!("{}F", "a".repeat(63)),
            format!("{}g", "a".repeat(63)),
            format!(" {}", "a".repeat(63)),
            format!("{}é", "a".repeat(62)),
        ] {
            assert_eq!(Sha256::parse(&bad), Err(Sha256Error), "{bad:?}");
            assert!(
                serde_json::from_value::<Sha256>(json!(bad)).is_err(),
                "{bad:?}"
            );
        }
        assert!(serde_json::from_value::<Sha256>(json!(5)).is_err());
    }

    #[test]
    fn sha256_from_bytes_is_lower_case_hex() {
        let mut digest = [0_u8; 32];
        digest[0] = 0xab;
        digest[31] = 0x0f;
        let h = Sha256::from_bytes(digest);
        assert_eq!(h.as_str(), format!("ab{}0f", "00".repeat(30)));
        assert_eq!(Sha256::parse(h.as_str()), Ok(h));
    }

    // --- Uploads ---

    #[test]
    fn upload_shapes() {
        let request = UploadCreateRequest {
            sha256: hash('a'),
            size: 5 * 1024 * 1024 * 1024,
        };
        round_trip(
            &request,
            json!({ "sha256": "a".repeat(64), "size": 5_368_709_120_u64 }),
        );
        assert!(
            serde_json::from_value::<UploadCreateRequest>(
                json!({ "sha256": "A".repeat(64), "size": 1 })
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<UploadCreateRequest>(
                json!({ "sha256": "a".repeat(64), "size": 1, "name": "x" })
            )
            .is_err()
        );
        assert!(
            serde_json::from_value::<UploadCreateRequest>(
                json!({ "sha256": "a".repeat(64), "size": -1 })
            )
            .is_err()
        );

        round_trip(
            &UploadCreateResponse::Exists { blob_id: uuid(1) },
            json!({ "status": "exists", "blob_id": uuid(1).to_string() }),
        );
        round_trip(
            &UploadCreateResponse::Created {
                upload_id: uuid(2),
                offset: 0,
                chunk_size: UPLOAD_CHUNK_SIZE,
                expires_at: t("2026-12-20T10:00:00Z"),
            },
            json!({
                "status": "created",
                "upload_id": uuid(2).to_string(),
                "offset": 0,
                "chunk_size": 4_194_304,
                "expires_at": "2026-12-20T10:00:00.000Z",
            }),
        );
        round_trip(
            &UploadCompleteResponse { blob_id: uuid(3) },
            json!({ "blob_id": uuid(3).to_string() }),
        );
    }

    #[test]
    fn blobs_check_shapes() {
        round_trip(
            &BlobsCheckRequest {
                hashes: vec![hash('a'), hash('b')],
            },
            json!({ "hashes": ["a".repeat(64), "b".repeat(64)] }),
        );
        assert!(serde_json::from_value::<BlobsCheckRequest>(json!({ "hashes": ["xyz"] })).is_err());
        round_trip(
            &BlobsCheckResponse {
                missing: vec![hash('c')],
            },
            json!({ "missing": ["c".repeat(64)] }),
        );
    }

    #[test]
    fn upload_statuses_round_trip() {
        for s in [
            UploadStatus::Open,
            UploadStatus::Completed,
            UploadStatus::Failed,
            UploadStatus::Expired,
        ] {
            assert_eq!(serde_json::to_value(s).unwrap(), json!(s.as_str()));
            assert_eq!(UploadStatus::parse(s.as_str()), Some(s));
        }
        assert_eq!(UploadStatus::parse("Open"), None);
    }

    // --- Snapshots ---

    #[test]
    fn triggers_round_trip_and_map_to_their_policy() {
        for (trigger, class) in [
            (SnapshotTrigger::Auto, RetentionClass::Auto),
            (SnapshotTrigger::Manual, RetentionClass::Manual),
            (SnapshotTrigger::PreRestore, RetentionClass::Manual),
            (SnapshotTrigger::CloudRestore, RetentionClass::Manual),
        ] {
            assert_eq!(
                serde_json::to_value(trigger).unwrap(),
                json!(trigger.as_str())
            );
            assert_eq!(SnapshotTrigger::parse(trigger.as_str()), Some(trigger));
            assert_eq!(trigger.retention_class(), class);
        }
        assert_eq!(
            SnapshotTrigger::CloudRestore.as_str(),
            "cloud_restore",
            "snake_case"
        );
        assert_eq!(SnapshotTrigger::parse("restore"), None);
    }

    #[test]
    fn commit_request_has_the_documented_shape() {
        let request = SnapshotCommitRequest {
            client_snapshot_id: uuid(1),
            created_at: t("2026-12-18T10:00:00Z"),
            trigger: SnapshotTrigger::Auto,
            files: vec![SnapshotFile {
                path: "slot1.sav".to_owned(),
                sha256: hash('a'),
                size: 1234,
                mtime: t("2026-12-18T09:59:00Z"),
            }],
        };
        let value = json!({
            "client_snapshot_id": uuid(1).to_string(),
            "created_at": "2026-12-18T10:00:00.000Z",
            "trigger": "auto",
            "files": [{
                "path": "slot1.sav",
                "sha256": "a".repeat(64),
                "size": 1234,
                "mtime": "2026-12-18T09:59:00.000Z",
            }],
        });
        round_trip(&request, value.clone());

        let mut extra = value.clone();
        extra["files"][0]["blob_id"] = json!(uuid(2).to_string());
        assert!(serde_json::from_value::<SnapshotCommitRequest>(extra).is_err());
        let mut extra = value.clone();
        extra["device_id"] = json!(uuid(2).to_string());
        assert!(serde_json::from_value::<SnapshotCommitRequest>(extra).is_err());
        let mut bad_trigger = value;
        bad_trigger["trigger"] = json!("Auto");
        assert!(serde_json::from_value::<SnapshotCommitRequest>(bad_trigger).is_err());
    }

    fn snapshot() -> (Snapshot, Value) {
        let snapshot = Snapshot {
            id: uuid(9),
            user_game_id: uuid(5),
            device_id: Some(uuid(4)),
            device_name: Some("Desk".to_owned()),
            trigger: SnapshotTrigger::PreRestore,
            file_count: 2,
            total_size: 6_000_000_000,
            created_at: t("2026-12-18T10:00:00Z"),
            uploaded_at: t("2026-12-18T10:01:00Z"),
            deleted_at: None,
            kept: false,
        };
        let value = json!({
            "id": uuid(9).to_string(),
            "user_game_id": uuid(5).to_string(),
            "device_id": uuid(4).to_string(),
            "device_name": "Desk",
            "trigger": "pre_restore",
            "file_count": 2,
            "total_size": 6_000_000_000_u64,
            "created_at": "2026-12-18T10:00:00.000Z",
            "uploaded_at": "2026-12-18T10:01:00.000Z",
            "deleted_at": null,
            "kept": false,
        });
        (snapshot, value)
    }

    #[test]
    fn snapshot_manifest_and_list_shapes() {
        let (snapshot, snapshot_value) = snapshot();
        round_trip(&snapshot, snapshot_value.clone());

        let manifest = SnapshotManifest {
            snapshot: snapshot.clone(),
            files: vec![SnapshotManifestFile {
                path: "a/b.sav".to_owned(),
                sha256: hash('d'),
                size: 7,
                mtime: t("2026-12-18T09:00:00Z"),
                blob_id: uuid(7),
            }],
        };
        round_trip(
            &manifest,
            json!({
                "snapshot": snapshot_value.clone(),
                "files": [{
                    "path": "a/b.sav",
                    "sha256": "d".repeat(64),
                    "size": 7,
                    "mtime": "2026-12-18T09:00:00.000Z",
                    "blob_id": uuid(7).to_string(),
                }],
            }),
        );

        let page = SnapshotListPage {
            snapshots: vec![snapshot.clone()],
            next_before: Some("cursor".to_owned()),
        };
        round_trip(
            &page,
            json!({ "snapshots": [snapshot_value.clone()], "next_before": "cursor" }),
        );

        let query: SnapshotListQuery = serde_json::from_value(json!({ "limit": 20 })).unwrap();
        assert_eq!(
            query,
            SnapshotListQuery {
                limit: Some(20),
                ..SnapshotListQuery::default()
            }
        );
        assert_eq!(
            serde_json::to_value(SnapshotListQuery::default()).unwrap(),
            json!({})
        );
        assert!(serde_json::from_value::<SnapshotListQuery>(json!({ "after": "x" })).is_err());

        let mut trashed = snapshot;
        trashed.deleted_at = Some(t("2026-12-19T00:00:00Z"));
        let mut trashed_value = snapshot_value;
        trashed_value["deleted_at"] = json!("2026-12-19T00:00:00.000Z");
        round_trip(
            &TrashList {
                snapshots: vec![TrashedSnapshot {
                    snapshot: trashed,
                    game_display_name: "Hades".to_owned(),
                    purge_at: t("2027-01-18T00:00:00Z"),
                }],
                next_before: None,
            },
            json!({
                "snapshots": [{
                    "snapshot": trashed_value,
                    "game_display_name": "Hades",
                    "purge_at": "2027-01-18T00:00:00.000Z",
                }],
            }),
        );
        round_trip(
            &TrashList {
                snapshots: vec![],
                next_before: Some("cursor".to_owned()),
            },
            json!({ "snapshots": [], "next_before": "cursor" }),
        );
        assert_eq!(
            serde_json::from_value::<TrashList>(json!({ "snapshots": [], "next_before": null }))
                .unwrap(),
            TrashList {
                snapshots: vec![],
                next_before: None,
            }
        );

        let query: TrashListQuery =
            serde_json::from_value(json!({ "before": "c", "limit": 20 })).unwrap();
        assert_eq!(
            query,
            TrashListQuery {
                before: Some("c".to_owned()),
                limit: Some(20),
            }
        );
        assert_eq!(
            serde_json::to_value(TrashListQuery::default()).unwrap(),
            json!({})
        );
        assert!(serde_json::from_value::<TrashListQuery>(json!({ "after": "x" })).is_err());
    }

    #[test]
    fn answers_accept_unknown_fields() {
        let (snapshot, mut value) = snapshot();
        value["later"] = json!(1);
        assert_eq!(serde_json::from_value::<Snapshot>(value).unwrap(), snapshot);
    }

    // --- Retention types ---

    #[test]
    fn retention_shapes_and_defaults() {
        let retention = GameRetention::default();
        let value = json!({
            "auto": { "keep_last": null, "keep_days": 30, "rule": "or" },
            "manual": { "keep_last": null, "keep_days": null, "rule": "or" },
        });
        round_trip(&retention, value.clone());
        assert_eq!(retention.check(), Ok(()));
        assert!(
            serde_json::from_value::<GameRetention>(json!({
                "auto": { "keep_last": null, "keep_days": 30, "rule": "or", "keep_weeks": 1 },
                "manual": { "keep_last": null, "keep_days": null, "rule": "or" },
            }))
            .is_err()
        );

        let request = RetentionUpdateRequest {
            auto: retention.auto,
            manual: RetentionPolicy {
                keep_last: Some(5),
                keep_days: Some(7),
                rule: RetentionRule::And,
            },
            dry_run: false,
        };
        let mut request_value = json!({
            "auto": value["auto"].clone(),
            "manual": { "keep_last": 5, "keep_days": 7, "rule": "and" },
            "dry_run": false,
        });
        round_trip(&request, request_value.clone());
        request_value.as_object_mut().unwrap().remove("dry_run");
        assert_eq!(
            serde_json::from_value::<RetentionUpdateRequest>(request_value.clone()).unwrap(),
            request,
            "dry_run defaults to false"
        );
        request_value["dry"] = json!(true);
        assert!(serde_json::from_value::<RetentionUpdateRequest>(request_value).is_err());
        assert_eq!(request.retention().manual, request.manual);

        round_trip(
            &RetentionUpdateResponse {
                retention,
                trashed: 3,
            },
            json!({ "retention": value, "trashed": 3 }),
        );

        for rule in [RetentionRule::And, RetentionRule::Or] {
            assert_eq!(serde_json::to_value(rule).unwrap(), json!(rule.as_str()));
            assert_eq!(RetentionRule::parse(rule.as_str()), Some(rule));
        }
        assert_eq!(RetentionRule::default(), RetentionRule::Or);
    }

    #[test]
    fn retention_ranges() {
        let p = |keep_last, keep_days| RetentionPolicy {
            keep_last,
            keep_days,
            rule: RetentionRule::Or,
        };
        for ok in [
            p(None, None),
            p(Some(1), Some(1)),
            p(Some(1000), Some(3650)),
        ] {
            assert_eq!(ok.check(), Ok(()), "{ok:?}");
        }
        assert_eq!(p(Some(0), None).check(), Err("keep_last"));
        assert_eq!(p(Some(1001), None).check(), Err("keep_last"));
        assert_eq!(p(None, Some(0)).check(), Err("keep_days"));
        assert_eq!(p(None, Some(3651)).check(), Err("keep_days"));

        let mut retention = GameRetention::default();
        retention.manual.keep_days = Some(0);
        assert_eq!(retention.check(), Err("manual.keep_days"));
        retention.auto.keep_last = Some(0);
        assert_eq!(retention.check(), Err("auto.keep_last"));
    }

    #[test]
    fn storage_usage_shape() {
        round_trip(
            &StorageUsage {
                used_bytes: 10_737_418_240,
                reserved_bytes: 4096,
                quota_bytes: None,
            },
            json!({ "used_bytes": 10_737_418_240_u64, "reserved_bytes": 4096, "quota_bytes": null }),
        );
    }

    // --- Error details ---

    #[test]
    fn error_details_shapes() {
        round_trip(
            &OffsetMismatchDetails { offset: 8_388_608 },
            json!({ "offset": 8_388_608 }),
        );
        round_trip(
            &UploadNotOpenDetails {
                status: UploadStatus::Expired,
            },
            json!({ "status": "expired" }),
        );
        round_trip(
            &QuotaExceededDetails {
                quota_bytes: 10,
                used_bytes: 8,
                reserved_bytes: 4,
            },
            json!({ "quota_bytes": 10, "used_bytes": 8, "reserved_bytes": 4 }),
        );
        round_trip(
            &MissingBlobsDetails {
                missing: vec![hash('e')],
            },
            json!({ "missing": ["e".repeat(64)] }),
        );
        round_trip(
            &InvalidManifestDetails {
                reason: ManifestProblem::PathInvalid,
                index: Some(3),
            },
            json!({ "reason": "path_invalid", "index": 3 }),
        );
        round_trip(
            &InvalidManifestDetails {
                reason: ManifestProblem::TooManyFiles,
                index: None,
            },
            json!({ "reason": "too_many_files" }),
        );
        for p in [
            ManifestProblem::TooManyFiles,
            ManifestProblem::PathInvalid,
            ManifestProblem::PathConflict,
            ManifestProblem::SizeMismatch,
            ManifestProblem::CreatedAtInFuture,
            ManifestProblem::CreatedAtTooOld,
        ] {
            assert_eq!(serde_json::to_value(p).unwrap(), json!(p.as_str()));
            assert_eq!(ManifestProblem::parse(p.as_str()), Some(p));
        }
    }

    // --- Path rules (the server's and the desktop's cases) ---

    #[track_caller]
    fn refused(path: &str, problem: PathProblem) {
        assert_eq!(validate_snapshot_path(path), Err(problem), "{path:?}");
    }

    #[test]
    fn plain_paths_pass() {
        for path in [
            "save.dat",
            "slot 1/save.dat",
            "a/b/c/d.sav",
            ".hidden",
            "a/.config",
            "...x",
            "con-fig.txt",
            "CONSOLE",
            "COM10",
            "LPT00.txt",
            "comma.txt",
            "nul_file",
            "auxiliary",
            "Ünïcödé/セーブ.dat",
            "😀 save",
            "a..b",
            "x .y",
            " leading space",
            "COM",
            "CONIN",
        ] {
            assert_eq!(validate_snapshot_path(path), Ok(()), "{path:?}");
        }
    }

    /// Windows cannot store `< > " | ? *` in a name: a snapshot made on Linux could not restore on Windows.
    #[test]
    fn characters_that_windows_cannot_store_are_refused() {
        for c in ['<', '>', '"', '|', '?', '*'] {
            refused(&c.to_string(), PathProblem::ReservedCharacter);
            refused(&format!("a{c}b"), PathProblem::ReservedCharacter);
            refused(&format!("saves/x{c}/y"), PathProblem::ReservedCharacter);
        }
        for path in [
            "a<b",
            "a>b",
            "say \"hi\"",
            "a|b",
            "what?",
            "*.sav",
            "a/b?c",
            "saves/x?/y",
        ] {
            refused(path, PathProblem::ReservedCharacter);
        }
        // The other ASCII punctuation is allowed.
        assert_eq!(validate_snapshot_path("a&b (1)[2]{3}#'!%.sav"), Ok(()));
        // The check order: a colon or a backslash comes first, a reserved character before every segment rule.
        refused("a:b?", PathProblem::Colon);
        refused("a\\b?", PathProblem::Backslash);
        refused("a?/../b", PathProblem::ReservedCharacter);
        refused("x?.", PathProblem::ReservedCharacter);
        // Only the ASCII characters: the full-width forms are not reserved and not best-fit look-alikes here.
        assert_eq!(validate_snapshot_path("what\u{ff1f}"), Ok(()));
        assert_eq!(validate_snapshot_path("\u{ff0a}.sav"), Ok(()));
    }

    /// Microsoft lists COM0 and LPT0 as reserved; cloud.md does not. The shared rules refuse them since 0.2.2.
    #[test]
    fn com0_and_lpt0_are_device_names() {
        for name in [
            "COM0",
            "com0",
            "Com0",
            "com0.txt",
            "com0.sav",
            "LPT0",
            "lpt0.txt",
            "LPT0 .log",
            "COM0  .x.y",
        ] {
            refused(name, PathProblem::DeviceName);
            refused(&format!("saves/{name}"), PathProblem::DeviceName);
            refused(&format!("{name}/save.dat"), PathProblem::DeviceName);
        }
        refused("saves/LPT0/x", PathProblem::DeviceName);
        // A longer number or a leading zero is no device.
        for path in ["COM00", "LPT00.txt", "COM01", "com0x", "LPT0-1.log"] {
            assert_eq!(validate_snapshot_path(path), Ok(()), "{path:?}");
        }
    }

    #[test]
    fn path_problems_have_snake_case_names() {
        let all = [
            (PathProblem::Empty, "empty"),
            (PathProblem::TooLong, "too_long"),
            (PathProblem::Absolute, "absolute"),
            (PathProblem::Control, "control"),
            (PathProblem::Backslash, "backslash"),
            (PathProblem::Colon, "colon"),
            (PathProblem::ReservedCharacter, "reserved_character"),
            (PathProblem::EmptySegment, "empty_segment"),
            (PathProblem::DotSegment, "dot_segment"),
            (PathProblem::TrailingDotOrSpace, "trailing_dot_or_space"),
            (PathProblem::DeviceName, "device_name"),
            (PathProblem::LookAlikeTraversal, "look_alike_traversal"),
        ];
        for (problem, name) in all {
            assert_eq!(problem.as_str(), name);
        }
    }

    #[test]
    fn empty_and_absolute_paths_are_refused() {
        refused("", PathProblem::Empty);
        refused("/save.dat", PathProblem::Absolute);
        refused("/", PathProblem::Absolute);
    }

    #[test]
    fn empty_segments_are_refused() {
        refused("a//b", PathProblem::EmptySegment);
        refused("a/", PathProblem::EmptySegment);
        refused("a/b/", PathProblem::EmptySegment);
    }

    #[test]
    fn dot_segments_are_refused() {
        refused("..", PathProblem::DotSegment);
        refused("../x", PathProblem::DotSegment);
        refused("a/../b", PathProblem::DotSegment);
        refused("a/..", PathProblem::DotSegment);
        refused(".", PathProblem::DotSegment);
        refused("./x", PathProblem::DotSegment);
        refused("a/./b", PathProblem::DotSegment);
    }

    #[test]
    fn a_trailing_dot_or_space_is_refused_in_every_segment() {
        refused("x.", PathProblem::TrailingDotOrSpace);
        refused("x ", PathProblem::TrailingDotOrSpace);
        refused("folder./x", PathProblem::TrailingDotOrSpace);
        refused("folder /x", PathProblem::TrailingDotOrSpace);
        refused("a/b...", PathProblem::TrailingDotOrSpace);
        refused("...", PathProblem::TrailingDotOrSpace);
        refused(". ", PathProblem::TrailingDotOrSpace);
    }

    #[test]
    fn backslashes_and_colons_are_refused() {
        refused(r"a\b", PathProblem::Backslash);
        refused(r"\\server\share", PathProblem::Backslash);
        refused(r"C:\x", PathProblem::Backslash);
        refused("a:b", PathProblem::Colon);
        refused("C:/x", PathProblem::Colon);
        refused("save.dat:stream", PathProblem::Colon);
        refused("c:", PathProblem::Colon);
    }

    #[test]
    fn nul_and_control_characters_are_refused() {
        refused("a\0b", PathProblem::Control);
        refused("a\nb", PathProblem::Control);
        refused("a\rb", PathProblem::Control);
        refused("a\tb", PathProblem::Control);
        refused("a\u{1b}[31m", PathProblem::Control);
        refused("a\u{7f}", PathProblem::Control);
        refused("a\u{85}", PathProblem::Control);
        refused("a\u{9f}", PathProblem::Control);
        assert_eq!(validate_snapshot_path("a\u{a0}b"), Ok(()));
    }

    #[test]
    fn device_names_are_refused_with_or_without_an_extension_in_any_case() {
        for name in [
            "CON",
            "con",
            "Con",
            "PRN",
            "AUX",
            "NUL",
            "COM1",
            "com9",
            "LPT1",
            "lpt9",
            "CON.txt",
            "con.tar.gz",
            "NUL.sav",
            "COM1.log",
            "LPT3.dat",
            "CON .txt",
            "COM1  .log",
            "CONIN$",
            "conout$",
            "conin$.txt",
            "COM\u{b9}",
            "lpt\u{b2}.x",
            "COM\u{b3}",
        ] {
            refused(name, PathProblem::DeviceName);
            refused(&format!("saves/{name}"), PathProblem::DeviceName);
            refused(&format!("{name}/save.dat"), PathProblem::DeviceName);
        }
        // Also a trailing dot: the earlier rule wins.
        refused("aux.", PathProblem::TrailingDotOrSpace);
        // Not ASCII case: `ｃｏｎ` (full width) is not a device.
        assert_eq!(validate_snapshot_path("\u{ff43}\u{ff4f}\u{ff4e}"), Ok(()));
        // Other superscripts and digits are not devices.
        assert_eq!(validate_snapshot_path("COM\u{2074}"), Ok(()));
        assert_eq!(validate_snapshot_path("COM11"), Ok(()));
    }

    #[test]
    fn look_alikes_that_best_fit_mapping_turns_into_a_traversal_are_refused() {
        for path in [
            "a\u{ff0f}..\u{ff0f}b",
            "x/a\u{ff0f}..\u{ff0f}b",
            "\u{ff0e}\u{ff0e}",
            "\u{ff0e}\u{ff0e}/x",
            "\u{ff0e}",
            ".\u{ff0e}",
            "\u{2024}\u{2024}",
            "a\u{2044}..\u{2044}b",
            "..\u{2215}a",
            "a\u{ff3c}..\u{ff3c}b",
            "..\u{2216}x",
            "a\u{29f5}\u{ff0e}\u{29f5}b",
            "\u{fe68}..\u{fe68}b",
            "\u{ff41}\u{ff1a}b",
            "C\u{a789}x",
            "save.dat\u{ff1a}stream",
            "\u{ff0f}etc",
            "a/\u{ff3c}x",
        ] {
            refused(path, PathProblem::LookAlikeTraversal);
        }
        for path in [
            "\u{30bb}\u{30fc}\u{30d6}\u{ff0f}1.sav",
            "x\u{ff3c}y",
            "a\u{ff0f}b\u{ff0f}c",
            "\u{ff0e}hidden",
            "a\u{ff0e}\u{ff0e}b",
            "1\u{2044}2",
            "v1\u{2024}2",
            "...\u{ff0f}x",
        ] {
            assert_eq!(validate_snapshot_path(path), Ok(()), "{path:?}");
        }
        // The earlier rules come first.
        refused("a\u{ff0f}..\u{ff0f}b.", PathProblem::TrailingDotOrSpace);
        refused("../a\u{ff0f}..\u{ff0f}b", PathProblem::DotSegment);
    }

    #[test]
    fn the_length_limit_is_1024_bytes() {
        let longest = "a".repeat(SNAPSHOT_PATH_MAX_BYTES);
        assert_eq!(validate_snapshot_path(&longest), Ok(()));
        refused(&format!("{longest}b"), PathProblem::TooLong);
        // Bytes, not characters: 512 two-byte characters fit, one more does not.
        let wide = "é".repeat(SNAPSHOT_PATH_MAX_BYTES / 2);
        assert_eq!(validate_snapshot_path(&wide), Ok(()));
        refused(&format!("{wide}é"), PathProblem::TooLong);
    }

    // --- The manifest check ---

    fn file(path: &str) -> SnapshotFile {
        SnapshotFile {
            path: path.to_owned(),
            sha256: hash('a'),
            size: 1,
            mtime: WireTime::UNIX_EPOCH,
        }
    }

    fn files(paths: &[&str]) -> Vec<SnapshotFile> {
        paths.iter().map(|p| file(p)).collect()
    }

    const NOW: &str = "2026-12-18T12:00:00Z";

    #[track_caller]
    fn manifest_fails(paths: &[&str], reason: ManifestProblem, index: Option<u32>) {
        assert_eq!(
            check_manifest(t(NOW), &files(paths), t(NOW)),
            Err(InvalidManifestDetails { reason, index }),
            "{paths:?}"
        );
    }

    #[test]
    fn a_valid_manifest_passes() {
        let now = t(NOW);
        assert_eq!(check_manifest(now, &[], now), Ok(()), "empty is valid");
        assert_eq!(
            check_manifest(
                now,
                &files(&["a.sav", "b.sav", "dir/a.sav", "dir/sub/a.sav", "dir2/x"]),
                now
            ),
            Ok(())
        );
        // A folder named like a file's prefix, but not its folder.
        assert_eq!(
            check_manifest(now, &files(&["save", "save2/x", "save.bak/x"]), now),
            Ok(())
        );
    }

    #[test]
    fn the_file_count_is_limited() {
        let now = t(NOW);
        let many: Vec<SnapshotFile> = (0..=MANIFEST_MAX_FILES)
            .map(|i| file(&format!("f{i}")))
            .collect();
        assert_eq!(
            check_manifest(now, &many[..MANIFEST_MAX_FILES], now),
            Ok(())
        );
        assert_eq!(
            check_manifest(now, &many, now),
            Err(InvalidManifestDetails {
                reason: ManifestProblem::TooManyFiles,
                index: None,
            })
        );
    }

    #[test]
    fn created_at_must_be_in_range() {
        let now = t(NOW);
        let check = |created: &str| check_manifest(t(created), &[], now).map_err(|d| d.reason);
        assert_eq!(check("2026-12-18T12:05:00Z"), Ok(()));
        assert_eq!(
            check("2026-12-18T12:05:00.001Z"),
            Err(ManifestProblem::CreatedAtInFuture)
        );
        assert_eq!(check("2000-01-01T00:00:00Z"), Ok(()));
        assert_eq!(
            check("1999-12-31T23:59:59.999Z"),
            Err(ManifestProblem::CreatedAtTooOld)
        );
        assert_eq!(
            check_manifest(t("1999-01-01T00:00:00Z"), &files(&["a/../b"]), now),
            Err(InvalidManifestDetails {
                reason: ManifestProblem::CreatedAtTooOld,
                index: None,
            }),
            "created_at before the files"
        );
    }

    #[test]
    fn the_first_bad_path_is_reported_with_its_index() {
        manifest_fails(&["ok", "a/../b"], ManifestProblem::PathInvalid, Some(1));
        manifest_fails(&["CON.txt"], ManifestProblem::PathInvalid, Some(0));
        manifest_fails(&["a", "b", ""], ManifestProblem::PathInvalid, Some(2));
        // The conflict at 1 comes before the bad path at 2.
        manifest_fails(&["a", "A", "x:y"], ManifestProblem::PathConflict, Some(1));
        manifest_fails(&["a", "x:y", "A"], ManifestProblem::PathInvalid, Some(1));
    }

    #[test]
    fn equal_paths_and_paths_that_differ_only_in_case_conflict() {
        manifest_fails(&["a.sav", "a.sav"], ManifestProblem::PathConflict, Some(1));
        manifest_fails(
            &["x", "Save/Slot1.sav", "save/slot1.SAV"],
            ManifestProblem::PathConflict,
            Some(2),
        );
        // Full Unicode lower-casing, not only ASCII.
        manifest_fails(&["ÄÖÜ", "äöü"], ManifestProblem::PathConflict, Some(1));
        manifest_fails(&["ΣΑΒΕ", "σαβε"], ManifestProblem::PathConflict, Some(1));
        manifest_fails(&["\u{1e9e}", "ß"], ManifestProblem::PathConflict, Some(1));
        manifest_fails(&["K", "\u{212a}"], ManifestProblem::PathConflict, Some(1));
    }

    #[test]
    fn paths_that_differ_only_in_unicode_normalization_conflict() {
        // `é` precomposed (NFC) and `e` + COMBINING ACUTE ACCENT (NFD).
        manifest_fails(
            &["caf\u{e9}", "cafe\u{301}"],
            ManifestProblem::PathConflict,
            Some(1),
        );
        manifest_fails(
            &["cafe\u{301}", "caf\u{e9}"],
            ManifestProblem::PathConflict,
            Some(1),
        );
        // With case too.
        manifest_fails(
            &["CAF\u{c9}", "cafe\u{301}"],
            ManifestProblem::PathConflict,
            Some(1),
        );
        manifest_fails(
            &["CAFE\u{301}", "caf\u{e9}"],
            ManifestProblem::PathConflict,
            Some(1),
        );
        // And as a folder.
        manifest_fails(
            &["caf\u{e9}/save", "x", "cafe\u{301}"],
            ManifestProblem::PathConflict,
            Some(2),
        );
        // Hangul: precomposed syllable and conjoining jamo.
        manifest_fails(
            &["\u{ac00}", "\u{1100}\u{1161}"],
            ManifestProblem::PathConflict,
            Some(1),
        );
        // Compatibility forms stay distinct: NFC, not NFKC.
        assert_eq!(
            check_manifest(t(NOW), &files(&["\u{fb01}", "fi", "\u{ff41}", "a"]), t(NOW)),
            Ok(())
        );
    }

    #[test]
    fn the_later_file_of_the_earliest_conflict_is_reported() {
        // (0, 2) conflicts; (1, 3) too, but 2 comes first.
        manifest_fails(
            &["a/b", "c", "a", "c/d"],
            ManifestProblem::PathConflict,
            Some(2),
        );
        manifest_fails(
            &["a", "b/c", "b", "a/x"],
            ManifestProblem::PathConflict,
            Some(2),
        );
        // A chain: every pair conflicts; the first pair is (0, 1).
        manifest_fails(
            &["a/a/a", "a", "a/a"],
            ManifestProblem::PathConflict,
            Some(1),
        );
        // Three equal keys.
        manifest_fails(
            &["x", "q", "X", "x"],
            ManifestProblem::PathConflict,
            Some(2),
        );
    }

    #[test]
    fn a_folder_conflict_is_found_past_names_that_sort_between() {
        // `-` and `.` sort before `/` in plain byte order.
        for paths in [
            ["save", "save-x", "save/y"],
            ["save/y", "save-x", "save"],
            ["save", "save.bak", "save/y"],
            ["save/y", "save.bak", "save"],
            ["save", "save 2", "Save/y"],
        ] {
            manifest_fails(&paths, ManifestProblem::PathConflict, Some(2));
        }
        assert_eq!(
            check_manifest(
                t(NOW),
                &files(&["save-x/y", "save", "save.bak", "save 2/z", "saves/a"]),
                t(NOW)
            ),
            Ok(())
        );
    }

    /// The pairwise definition of a conflict, against which [`check_manifest`] is compared.
    fn first_conflict_pairwise(paths: &[String]) -> Option<usize> {
        let keys: Vec<String> = paths
            .iter()
            .map(|p| p.nfd().collect::<String>().to_lowercase().nfc().collect())
            .collect();
        let folder_of = |a: &str, b: &str| {
            b.len() > a.len() && b.starts_with(a) && b.as_bytes()[a.len()] == b'/'
        };
        (0..keys.len()).find(|&i| {
            (0..i).any(|j| {
                keys[i] == keys[j] || folder_of(&keys[i], &keys[j]) || folder_of(&keys[j], &keys[i])
            })
        })
    }

    #[test]
    fn the_sorted_check_finds_what_the_pairwise_check_finds() {
        const SEGMENTS: [&str; 8] = ["a", "A", "a-", "a.b", "b", "\u{e9}", "e\u{301}", "a b"];
        // A small deterministic generator (xorshift), so the test needs no dependency.
        let mut state: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % bound as u64).unwrap()
        };
        let mut conflicts = 0;
        for _ in 0..5000 {
            let count = 1 + next(7);
            let paths: Vec<String> = (0..count)
                .map(|_| {
                    let depth = 1 + next(3);
                    (0..depth)
                        .map(|_| SEGMENTS[next(SEGMENTS.len())])
                        .collect::<Vec<_>>()
                        .join("/")
                })
                .collect();
            let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
            let expected = first_conflict_pairwise(&paths).map(|i| InvalidManifestDetails {
                reason: ManifestProblem::PathConflict,
                index: Some(u32::try_from(i).unwrap()),
            });
            conflicts += usize::from(expected.is_some());
            assert_eq!(
                check_manifest(t(NOW), &files(&refs), t(NOW)).err(),
                expected,
                "{paths:?}"
            );
        }
        // Both outcomes are well covered.
        assert!((1000..4000).contains(&conflicts), "{conflicts}");
    }

    /// H1: a manifest of deep paths once kept every folder of every path as its own string (about 4 GB for this
    /// one). Now the memory is the folded paths (about 15 MB here).
    #[test]
    fn many_deep_paths_check_quickly() {
        let paths: Vec<SnapshotFile> = (0..14_400)
            .map(|i| {
                let path = format!("{i:06}{}", "/a".repeat((SNAPSHOT_PATH_MAX_BYTES - 6) / 2));
                assert_eq!(path.len(), SNAPSHOT_PATH_MAX_BYTES);
                file(&path)
            })
            .collect();
        let started = std::time::Instant::now();
        assert_eq!(check_manifest(t(NOW), &paths, t(NOW)), Ok(()));
        let elapsed = started.elapsed();
        assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
        println!("14 400 deep paths checked in {elapsed:?}");
    }

    #[test]
    fn a_file_cannot_also_be_a_folder() {
        manifest_fails(
            &["save", "save/slot1"],
            ManifestProblem::PathConflict,
            Some(1),
        );
        manifest_fails(
            &["save/slot1", "save"],
            ManifestProblem::PathConflict,
            Some(1),
        );
        manifest_fails(&["a/b/c", "A/B"], ManifestProblem::PathConflict, Some(1));
        manifest_fails(&["A/B", "a/b/c/d"], ManifestProblem::PathConflict, Some(1));
    }

    #[test]
    fn the_conflict_key_folds_case_and_normalization_and_keeps_the_slashes() {
        // The ASCII fast path.
        assert_eq!(path_conflict_key("Saves/Slot1.SAV"), "saves/slot1.sav");
        assert_eq!(path_conflict_key("a b/c-d_e.f"), "a b/c-d_e.f");
        // NFC and NFD `é`, in either case, give one key, in NFC.
        for path in [
            "caf\u{e9}/x",
            "cafe\u{301}/x",
            "CAF\u{c9}/X",
            "CAFE\u{301}/X",
        ] {
            assert_eq!(path_conflict_key(path), "caf\u{e9}/x", "{path:?}");
        }
        // Full lower-casing, not ASCII only.
        assert_eq!(path_conflict_key("\u{c4}RGER"), "\u{e4}rger");
        assert_eq!(path_conflict_key("\u{1e9e}"), "\u{df}");
        assert_eq!(path_conflict_key("\u{212a}"), "k");
        // Kept apart: other characters and full-width forms.
        assert_ne!(path_conflict_key("save"), path_conflict_key("save-2"));
        assert_ne!(path_conflict_key("a"), path_conflict_key("\u{ff41}"));
    }

    /// The rule that the doc of [`path_conflict_key`] states: two valid paths conflict when their keys are equal or
    /// one key followed by `/` is a prefix of the other. The desktop's walk relies on it to skip clashing files.
    #[test]
    fn two_paths_conflict_exactly_when_their_keys_say_so() {
        let by_keys = |a: &str, b: &str| {
            let (a, b) = (path_conflict_key(a), path_conflict_key(b));
            a == b || b.starts_with(&format!("{a}/")) || a.starts_with(&format!("{b}/"))
        };
        let paths = [
            "save",
            "Save",
            "save/slot1",
            "SAVE/Slot1/x",
            "save-2/x",
            "save.bak",
            "saves",
            "caf\u{e9}",
            "cafe\u{301}/a",
            "CAF\u{c9}.dat",
            "\u{1e9e}",
            "\u{df}/x",
        ];
        for a in paths {
            for b in paths {
                if a == b {
                    continue;
                }
                let checked = check_manifest(t(NOW), &files(&[a, b]), t(NOW)).is_err();
                assert_eq!(by_keys(a, b), checked, "{a:?} {b:?}");
            }
        }
        assert!(by_keys("save", "Save/slot1"));
        assert!(!by_keys("save", "save-2/x"));
    }

    /// The desktop's walk keeps the first of clashing files and skips the rest, with these keys.
    #[test]
    fn a_walk_can_skip_clashing_files_with_the_keys() {
        let walked = [
            "Save.dat",
            "save.DAT",
            "slot",
            "Slot/a",
            "x/y",
            "X",
            "caf\u{e9}",
            "cafe\u{301}",
        ];
        let mut kept: Vec<String> = Vec::new();
        let mut skipped = Vec::new();
        for path in walked {
            let key = path_conflict_key(path);
            let clash = kept.iter().any(|k| {
                *k == key || key.starts_with(&format!("{k}/")) || k.starts_with(&format!("{key}/"))
            });
            if clash {
                skipped.push(path);
            } else {
                kept.push(key);
            }
        }
        assert_eq!(skipped, ["save.DAT", "Slot/a", "X", "cafe\u{301}"]);
        let kept_paths = ["Save.dat", "slot", "x/y", "caf\u{e9}"];
        assert_eq!(check_manifest(t(NOW), &files(&kept_paths), t(NOW)), Ok(()));
    }

    // --- Retention (the desktop's table, plus `kept` and `cloud_restore`) ---

    use SnapshotTrigger::{Auto as A, CloudRestore as C, Manual as M, PreRestore as P};

    const DAY: i64 = DAY_MS;
    const NOW_MS: i64 = 20_000 * DAY;

    const NONE: RetentionPolicy = RetentionPolicy::KEEP_ALL;

    const fn policy(
        keep_last: Option<u32>,
        keep_days: Option<u32>,
        rule: RetentionRule,
    ) -> RetentionPolicy {
        RetentionPolicy {
            keep_last,
            keep_days,
            rule,
        }
    }

    /// The default auto policy: newer than 30 days.
    const AUTO_DEFAULT: RetentionPolicy = policy(None, Some(30), RetentionRule::Or);

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn ms(value: i64) -> WireTime {
        WireTime::from_unix_ms(value).unwrap()
    }

    /// `days` days before [`NOW_MS`].
    const fn ago(days: i64) -> i64 {
        NOW_MS - days * DAY
    }

    /// `(id, trigger, created_at)`, none kept.
    fn snaps(list: &[(u128, SnapshotTrigger, i64)]) -> Vec<RetentionCandidate> {
        list.iter()
            .map(|&(n, trigger, created_at)| RetentionCandidate {
                id: id(n),
                trigger,
                created_at: ms(created_at),
                kept: false,
            })
            .collect()
    }

    fn expire(
        snapshots: &[RetentionCandidate],
        auto: RetentionPolicy,
        manual: RetentionPolicy,
    ) -> Vec<Uuid> {
        let mut expired =
            snapshots_to_expire(snapshots, &GameRetention { auto, manual }, ms(NOW_MS));
        expired.sort();
        expired
    }

    fn ids(list: &[u128]) -> Vec<Uuid> {
        let mut ids: Vec<Uuid> = list.iter().map(|&n| id(n)).collect();
        ids.sort();
        ids
    }

    struct Case {
        name: &'static str,
        snapshots: Vec<(u128, SnapshotTrigger, i64)>,
        auto: RetentionPolicy,
        manual: RetentionPolicy,
        /// The expired IDs, in any order.
        expired: Vec<u128>,
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn the_policies_expire_exactly_what_the_desktop_does() {
        use RetentionRule::{And, Or};
        let cases = vec![
            Case {
                name: "no snapshots",
                snapshots: vec![],
                auto: AUTO_DEFAULT,
                manual: NONE,
                expired: vec![],
            },
            Case {
                name: "defaults: auto older than 30 days goes, manual stays",
                snapshots: vec![
                    (1, A, ago(1)),
                    (2, A, ago(31)),
                    (3, A, ago(40)),
                    (4, M, ago(100)),
                    (5, P, ago(200)),
                    (6, C, ago(300)),
                ],
                auto: AUTO_DEFAULT,
                manual: NONE,
                expired: vec![2, 3],
            },
            Case {
                name: "no limits: nothing",
                snapshots: vec![(1, A, ago(1)), (2, A, ago(500)), (3, M, ago(900))],
                auto: NONE,
                manual: policy(None, None, And),
                expired: vec![],
            },
            Case {
                name: "keep_last only, rule and: the rule has no effect",
                snapshots: vec![
                    (1, A, ago(1)),
                    (2, A, ago(2)),
                    (3, A, ago(3)),
                    (4, A, ago(4)),
                ],
                auto: policy(Some(2), None, And),
                manual: NONE,
                expired: vec![3, 4],
            },
            Case {
                name: "keep_last only, rule or",
                snapshots: vec![
                    (1, A, ago(1)),
                    (2, A, ago(2)),
                    (3, A, ago(3)),
                    (4, A, ago(4)),
                ],
                auto: policy(Some(2), None, Or),
                manual: NONE,
                expired: vec![3, 4],
            },
            Case {
                name: "keep_days only, rule and: the rule has no effect",
                snapshots: vec![(1, A, ago(1)), (2, A, ago(6)), (3, A, ago(10))],
                auto: policy(None, Some(5), And),
                manual: NONE,
                expired: vec![2, 3],
            },
            Case {
                name: "or: newest N or newer than X days",
                snapshots: vec![
                    (1, A, ago(1)),
                    (2, A, ago(2)),
                    (3, A, ago(6)),
                    (4, A, ago(10)),
                ],
                auto: policy(Some(1), Some(5), Or),
                manual: NONE,
                expired: vec![3, 4],
            },
            Case {
                name: "or: N keeps old ones that the days would expire",
                snapshots: vec![(1, A, ago(10)), (2, A, ago(20)), (3, A, ago(30))],
                auto: policy(Some(2), Some(5), Or),
                manual: NONE,
                expired: vec![3],
            },
            Case {
                name: "and: newest N and newer than X days",
                snapshots: vec![(1, A, ago(1)), (2, A, ago(2)), (3, A, ago(6))],
                auto: policy(Some(1), Some(5), And),
                manual: NONE,
                expired: vec![2, 3],
            },
            Case {
                name: "and: the days expire among the newest N",
                snapshots: vec![(1, M, ago(1)), (2, A, ago(2)), (3, A, ago(9))],
                auto: policy(Some(5), Some(5), And),
                manual: NONE,
                expired: vec![3],
            },
            Case {
                name: "the newest snapshot of the game never expires",
                snapshots: vec![(1, A, ago(100)), (2, A, ago(200))],
                auto: AUTO_DEFAULT,
                manual: NONE,
                expired: vec![2],
            },
            Case {
                name: "the newest survives an and-rule that keeps nothing else",
                snapshots: vec![(1, A, ago(50))],
                auto: policy(Some(1), Some(1), And),
                manual: NONE,
                expired: vec![],
            },
            Case {
                name: "the newest over all triggers: a newer manual one lets old autos go",
                snapshots: vec![(1, M, ago(1)), (2, A, ago(100)), (3, A, ago(200))],
                auto: AUTO_DEFAULT,
                manual: NONE,
                expired: vec![2, 3],
            },
            Case {
                name: "the newest is a manual one that its own policy would expire",
                snapshots: vec![(1, M, ago(90)), (2, M, ago(95)), (3, A, ago(100))],
                auto: AUTO_DEFAULT,
                manual: policy(None, Some(7), Or),
                expired: vec![2, 3],
            },
            Case {
                name: "a future created_at counts as new",
                snapshots: vec![(1, A, NOW_MS + 3 * DAY), (2, A, ago(1)), (3, A, ago(3))],
                auto: policy(None, Some(2), Or),
                manual: NONE,
                expired: vec![3],
            },
            Case {
                name: "a future created_at is the newest for keep_last",
                snapshots: vec![(1, A, NOW_MS + DAY), (2, A, ago(1)), (3, M, ago(2))],
                auto: policy(Some(1), None, Or),
                manual: NONE,
                expired: vec![2],
            },
            Case {
                name: "exactly X days old is not newer than X days",
                snapshots: vec![(1, A, ago(1)), (2, A, ago(5)), (3, A, ago(5) + 1)],
                auto: policy(None, Some(5), Or),
                manual: NONE,
                expired: vec![2],
            },
            Case {
                name: "pre_restore and cloud_restore are under the manual policy",
                snapshots: vec![
                    (1, M, ago(1)),
                    (2, P, ago(2)),
                    (3, C, ago(3)),
                    (4, M, ago(4)),
                    (5, A, ago(5)),
                ],
                auto: NONE,
                manual: policy(Some(1), None, Or),
                expired: vec![2, 3, 4],
            },
            Case {
                name: "the auto policy does not touch pre_restore or cloud_restore",
                snapshots: vec![
                    (1, A, ago(1)),
                    (2, P, ago(50)),
                    (3, C, ago(60)),
                    (4, A, ago(70)),
                ],
                auto: policy(Some(1), None, Or),
                manual: NONE,
                expired: vec![4],
            },
            Case {
                name: "each policy counts its own snapshots",
                snapshots: vec![
                    (1, A, ago(1)),
                    (2, M, ago(2)),
                    (3, A, ago(3)),
                    (4, M, ago(4)),
                    (5, P, ago(5)),
                ],
                auto: policy(Some(1), None, Or),
                manual: policy(Some(2), None, Or),
                expired: vec![3, 5],
            },
            Case {
                name: "ties in created_at are broken by ID: the larger ID is newer",
                snapshots: vec![
                    (1, M, ago(0)),
                    (7, A, ago(3)),
                    (9, A, ago(3)),
                    (8, A, ago(3)),
                ],
                auto: policy(Some(1), None, Or),
                manual: NONE,
                expired: vec![7, 8],
            },
            Case {
                name: "a tie for the newest of the game: the larger ID stays",
                snapshots: vec![(2, A, ago(40)), (5, A, ago(40))],
                auto: AUTO_DEFAULT,
                manual: NONE,
                expired: vec![2],
            },
            Case {
                name: "the largest limits",
                snapshots: vec![(1, A, ago(3650) + 1), (2, A, ago(3651))],
                auto: policy(Some(1000), Some(3650), And),
                manual: NONE,
                expired: vec![2],
            },
        ];
        for case in cases {
            assert_eq!(
                expire(&snaps(&case.snapshots), case.auto, case.manual),
                ids(&case.expired),
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn the_order_of_the_input_does_not_matter() {
        let list = [
            (1, A, ago(1)),
            (2, A, ago(2)),
            (3, M, ago(3)),
            (4, A, ago(40)),
            (5, P, ago(41)),
        ];
        let manual = policy(Some(1), None, RetentionRule::Or);
        let forward = expire(&snaps(&list), AUTO_DEFAULT, manual);
        let mut reversed = list.to_vec();
        reversed.reverse();
        let backward = expire(&snaps(&reversed), AUTO_DEFAULT, manual);
        assert_eq!(forward, backward);
        assert_eq!(forward, ids(&[4, 5]));
    }

    #[test]
    fn the_result_is_newest_first() {
        let list = snaps(&[
            (1, A, ago(1)),
            (2, A, ago(50)),
            (3, A, ago(40)),
            (4, A, ago(60)),
        ]);
        let expired = snapshots_to_expire(
            &list,
            &GameRetention {
                auto: AUTO_DEFAULT,
                manual: NONE,
            },
            ms(NOW_MS),
        );
        assert_eq!(expired, vec![id(3), id(2), id(4)]);
    }

    #[test]
    fn a_kept_snapshot_never_expires_and_still_takes_its_rank() {
        let mut list = snaps(&[
            (1, A, ago(1)),
            (2, A, ago(2)),
            (3, A, ago(3)),
            (4, A, ago(4)),
            (5, M, ago(400)),
        ]);
        // Kept: 2 (inside the newest 2 anyway), 4 (outside them), and 5 (the manual policy would expire it).
        for snapshot in &mut list {
            if [id(2), id(4), id(5)].contains(&snapshot.id) {
                snapshot.kept = true;
            }
        }
        let auto = policy(Some(2), None, RetentionRule::Or);
        let manual = policy(None, Some(30), RetentionRule::Or);
        // 3 is third among the autos, so it goes; 4 is kept.
        assert_eq!(expire(&list, auto, manual), ids(&[3]));

        // Without `kept`, 3, 4 and 5 go.
        for snapshot in &mut list {
            snapshot.kept = false;
        }
        assert_eq!(expire(&list, auto, manual), ids(&[3, 4, 5]));
    }
}
