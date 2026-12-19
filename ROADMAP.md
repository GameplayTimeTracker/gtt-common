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

## C2: Social wire types

For S2 and D2.

- The `protocol` types of presence and the SSE feed, public profiles, profile pictures, privacy settings and private
  sessions, and rankings.
- The types of the SGDB proxy's asset and image routes. The `sgdb` client already lists assets and downloads images.
- A tag that the server and the desktop pin.
