# gtt-common

The Rust code that [GTT Desktop](https://github.com/GameplayTimeTracker/gtt-desktop) and
[GTT Cloud](https://github.com/GameplayTimeTracker/gtt-server) share:

- `crates/protocol`: the wire types of the cloud API
- `crates/sgdb`: the SteamGridDB client (HTTPS only, no redirects, timeouts and size caps)

Both products take these crates as git dependencies pinned to a tag of this repository:

```toml
protocol = { git = "https://github.com/GameplayTimeTracker/gtt-common", tag = "v0.4.0" }
sgdb = { git = "https://github.com/GameplayTimeTracker/gtt-common", tag = "v0.4.0" }
```

A change to the API lands here first and gets a tag. Then the server moves its pin and releases, then the desktop
([ADR 0054](docs/decisions/0054-three-repositories-and-a-published-server-image.md)). The docs and the Claude skills
are the same in all three repositories
([ADR 0057](docs/decisions/0057-the-split-now-with-shared-docs-and-skills-in-every-repository.md)). The plan for this
repository: [ROADMAP.md](ROADMAP.md).

## License

GNU General Public License v3.0. See [LICENSE](LICENSE).
