# gtt-common roadmap

The milestones of this repository, in build order. They are named C1, C2, …
([ADR 0058](docs/decisions/0058-each-repository-has-its-own-roadmap.md)). Each one ends in a tag that the server and
the desktop then pin: a change to the API lands here first, then in the server, then in the desktop
([ADR 0054](docs/decisions/0054-three-repositories-and-a-published-server-image.md)). The milestones that use these
crates are in the [gtt-server](https://github.com/GameplayTimeTracker/gtt-server/blob/main/ROADMAP.md) (S1, S2, …)
and [gtt-desktop](https://github.com/GameplayTimeTracker/gtt-desktop/blob/rewrite/ROADMAP.md) (D1, D2, …) roadmaps.

## Before the split

`protocol` and `sgdb` were built in the project-wide milestones M2 to M6, and `v0.1.0` is the first tag. The record is
in [docs/roadmap.md](docs/roadmap.md).

## C1: Save sync wire types

For S1 and D1.

- The `protocol` types of save sync: resumable uploads, `blobs:check`, snapshot manifests and commits, snapshot lists,
  restores and downloads, and their error codes ([cloud.md](docs/architecture/cloud.md),
  [sync.md](docs/architecture/sync.md)).
- A tag that the server and the desktop pin.

**Done.** `v0.2.0` added `protocol::saves`: resumable uploads with the tus header names, `blobs:check`, snapshot
manifests, commits, lists, the trash and retention, the user's storage use, and the error codes with typed details; the
additive changes to `ServerInfo` (`save_storage`), to the resolve and map requests (an optional retention policy) and
to the user game (`snapshot_count`, `latest_snapshot_at`); and the shared rules as pure functions that the server
calls and D1 can adopt: the path rules, the manifest check and the retention decision
([ADR 0059](docs/decisions/0059-save-sync-wire-types-their-release-and-the-save-storage-flag.md)). `v0.2.1` holds the
fixes of the S1 security review ([ADR 0066](docs/decisions/0066-s1-security-review-decisions.md)): the manifest check
runs in linear memory, compares NFC-normalized, lower-cased names, and refuses look-alike traversal; the trash list is
paged; and `snapshots.busy` is a new code. The server pins `v0.2.1`. `v0.2.2` makes the path rules the only ones
([ADR 0067](docs/decisions/0067-d1-cloud-backups-switches-existing-snapshots-shared-rules-and-cloud-restore.md)): they
also refuse `< > " | ? *` and the device names `COM0` and `LPT0`, and `path_conflict_key` gives the folded key that the
manifest check compares, so the desktop can drop its own copies. Not tested: the desktop against these types, which
comes with D1, and the path rules on a real Windows restore.

## C2: Social wire types

For S2 and D2. C2 and C3 split the wire types of M8 as S2 and S3 split the server's part
([ADR 0070](docs/decisions/0070-s2-splits-into-social-core-and-pictures-sgdb-images-and-admin-tools.md)).

- The `protocol` types of presence and the SSE feed, privacy settings and private sessions, public profiles, and
  rankings.
- A tag that the server and the desktop pin.

**Done.** `v0.3.0` added the modules `privacy` (the settings, the private session and its request), `presence` (the
live session, the feed and the stream events, with their limits as constants) and `public` (users, games, profiles,
shared stats and rankings), the error and detail codes of the social routes, and `ServerInfo.social`
([ADR 0072](docs/decisions/0072-c2-social-wire-types-their-release-and-the-s2-routes.md)). `v0.3.1` holds the fixes of
the S2 security review ([ADR 0079](docs/decisions/0079-s2-security-review-and-implementation-details.md)): every mode of
the private session request refuses unknown fields, and `users.purge_due` is a new code. The server pins `v0.3.1`. Not
tested: the desktop against these types, which comes with D2.

## C3: Wire types of pictures, SGDB images and admin tools

For S3 and D2.

- The `protocol` types of profile pictures, the catalog merge and the audit log view.
- The types of the SGDB proxy's asset and image routes. The `sgdb` client already lists assets and downloads images.
- A tag that the server and the desktop pin.

**Done.** `v0.4.0` added the modules `pictures` (the picture list, the pick request, the crop query, the sizes and the
limits), `catalog` (the catalog page, the merge request, its preview with the folds, and its result) and `audit` (the
entry with its users and details, the page, the queries, and the lists of actions and target types), the SGDB asset
kinds and assets in `sgdb`, `PublicUser.avatar` and `PublicGame.sgdb_id`, the error codes of pictures and the merge, and
`ServerInfo.pictures` ([ADR 0082](docs/decisions/0082-c3-wire-types-their-release-and-the-s3-routes.md)). The S3
security review needed no change here ([ADR 0088](docs/decisions/0088-s3-security-review-and-implementation-details.md)).
The server pins `v0.4.0`. Not tested: the desktop against these types, which comes with D2.

## C4: Stats over long ranges

For S5 ([ADR 0096](docs/decisions/0096-theme-sync-and-the-web-theme-editor-are-d5-and-the-releases-come-last.md) § 2).

- The wire types of `GET /api/v1/stats/daily` for ranges of several years, in place of the limit of 366 days.
- A tag that the server pins.

**Done.** `v0.5.0` replaced the daily stats types in `stats`: the query with `unit` and `week_start`, the answer with
the ranked games and the buckets, and the limits `STATS_MAX_DAYS`, `STATS_MAX_BUCKETS` and `STATS_TOP_GAMES`
([ADR 0098](docs/decisions/0098-stats-over-long-ranges-buckets-and-the-split-per-game.md)). The security review of D4
needed no change here ([ADR 0102](docs/decisions/0102-d4-security-review-and-implementation-details.md)). The server
pins `v0.5.0`. Not tested: the desktop against these types; it does not read this route.

## C5: Wire types of theme and palette sync

For S6 and D5 ([ADR 0096](docs/decisions/0096-theme-sync-and-the-web-theme-editor-are-d5-and-the-releases-come-last.md) § 3).

- The `protocol` types of the user's themes, the theme in use and the chart palettes, with their limits and error codes.
- A tag that the server and the desktop pin.
