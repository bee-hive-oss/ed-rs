# ed-rs scoreboard

How far the Rust port is, measured after merges to `main`. Rows are only ever
added at the bottom, never edited or removed, so the history stays readable.

Each row is measured in the same sealed rootless Podman image the hive runner
uses (GNU ed 1.22.6, no network, source read-only):

- **Cargo tests**: unit tests passing in `cargo test`.
- **Clippy**: `cargo clippy --all-targets -- -D warnings`.
- **Self-check**: `./check.sh --self-check`, which proves the harness itself
  against real GNU ed (243/243 means the yardstick is sound).
- **Starter cases**: `tests/diff_harness.py`, the 20 cases in `tests/cases/`,
  ed-rs output compared byte for byte with GNU ed.
- **GNU ed testsuite**: the official GNU ed 1.22.6 suite run against
  `target/release/ed-rs`. `./check.sh` stops after the starter cases when
  any fail, so this column runs the suite directly.

Make a row with `python3 -m hive_runner.scoreboard --clone .` from the
hive-runner repo, then append it below.

| Date (CT) | Commit | Cargo tests | Clippy | Self-check | Starter cases | GNU ed testsuite | Note |
|---|---|---|---|---|---|---|---|
| 2026-11-20 11:23 | `3f744a0` | 37 pass | clean | green | 0/20 | 86/243 | buffer and address (#4), one-command stubs (#13) |
| 2026-11-25 12:28 | `aa45d12` | 89 pass | clean | green | 0/20 | 86/243 | #21 q/Q, #22 =, #23 f, #31 Nori's starter files, #24 d, #25 p, #27 n, #28 l, #29 a, #30 i |
| 2026-11-25 16:54 | `a9574a1` | 102 pass | clean | green | 0/20 | 86/243 | through ticket #69 (PRs #92 to #119 merged Nov 25); binary still stops at stdin read (ticket #33 open) |
| 2026-11-25 17:23 | `1a1289b` | 117 pass | clean | green | 10/20 | 86/243 | through ticket #41 (PRs #120 to #132 merged Nov 25, input wiring); binary now reads and runs commands, GNU suite waits on r/w/s/g/u (tickets #70 to #91) |
| 2026-11-25 17:31 | `8fc9eb2` | 123 pass | clean | green | 15/20 | 111/243 | through ticket #80 (PRs #133 to #144 merged Nov 25: E, e, g, v, G, V, h, H, j, k, m) |
| 2026-11-25 17:44 | `339eecd` | 124 pass | clean | green | 20/20 | 170/243 | through ticket #88 (PRs #145 to #153 merged Nov 25: P, r, s, t, u, w, W, x) |
| 2026-11-25 18:11 | `f624c00` | 125 pass | clean | green | 20/20 | 182/243 | through ticket #91 (PRs #155, #157, #159 merged Nov 25: z, !, null command) |
| 2026-11-25 20:51 | `37b9b6e` | 125 pass | clean | green | 20/20 | 242/243 | through ticket #165 (PRs #168, #169, and #171 merged Nov 25: piped errors, start-up, global list; PR #170 unbuffered stdin left open, conflicts with #169 on startup.rs; wrapper counts start-up checks #167) |
| 2026-11-25 21:00 | `99f724f` | 125 pass | clean | green | 20/20 | 243/243 | through ticket #165 plus #170 unbuffered stdin (PRs #168-#171 merged Nov 25) |

Coverage columns added 2026-11-26. New rows include C lines %, C branches %, Rust lines %, and Rust branches % from the GitHub coverage run on that commit (Rust figures are the GNU test suite alone). Earlier rows keep their original columns.

| Date (CT) | Commit | Cargo tests | Clippy | Self-check | Starter cases | GNU ed testsuite | C lines % | C branches % | Rust lines % | Rust branches % | Note |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-11-26 18:19 | `37f10d0` | 126 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 79.7% | 66.2% | PR #185 merged Nov 26: Diagnose empty and trailing-slash names as Invalid filename |
| 2026-11-26 18:23 | `3dc7c25` | 127 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 79.7% | 66.2% | PR #186 merged Nov 26: Print backslashes in f output without doubling them |
| 2026-11-26 18:49 | `992e33d` | 127 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 79.7% | 66.2% | PR #187 merged Nov 26: Add the shared repo-index.toml |
| 2026-11-26 18:52 | `def115e` | 127 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 79.7% | 66.2% | PR #188 merged Nov 26: AGENTS.md: never use git worktree; plain clone per ticket |
| 2026-11-26 18:59 | `9ef0573` | 127 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 79.7% | 66.2% | PR #189 merged Nov 26: Point README and src doc comments at GNU ed 1.22.6 |
| 2026-11-26 19:00 | `c9c29e0` | 127 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 79.7% | 66.2% | Yardstick text moved to GNU ed 1.22.6. Coverage figures carried from `992e33d` (no code change). |
| 2026-11-27 13:12 | `dceea4c` | 127 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 79.7% | 66.2% | PR #190 merged Nov 27: Move the ed-rs yardstick from GNU ed 1.22.4 to 1.22.6 |
| 2026-12-03 14:26 | `182e651` | 129 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 79.7% | 66.2% | PR #209 merged Dec 3: Print raw bytes, not their UTF-8 form, in f output |
| 2026-12-03 14:32 | `65c1e5a` | 130 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 79.8% | 66.2% | PR #210 merged Dec 3: Do not panic on a file name argument that is not UTF-8 |
| 2026-12-03 14:38 | `252d7af` | 134 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.9% | 66.2% | PR #211 merged Dec 3: Add the show_strerror helper and quiet flag for file errors (groundwork) |
| 2026-12-03 14:44 | `942d015` | 135 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.9% | 66.2% | PR #212 merged Dec 3: Set the file-error quiet flag from -q at start-up |
| 2026-12-03 14:50 | `dc93a3d` | 135 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 79.4% | 66.1% | PR #213 merged Dec 3: Print the system error for a file that cannot be read (r, e, and the start-up file) |
| 2026-12-03 14:56 | `a6fbffd` | 135 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 79.3% | 66.1% | PR #214 merged Dec 3: Print the system error for a file that cannot be written (w and W) |
| 2026-12-03 15:02 | `2ddab54` | 136 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 79.3% | 66.1% | PR #215 merged Dec 3: Empty the cut buffer when e or E reads a new file |
| 2026-12-03 15:08 | `8e7b1a1` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.6% | 64.9% | PR #216 merged Dec 3: Use the LINES environment variable for the initial z window |
| 2026-12-03 15:14 | `448b445` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.6% | 64.9% | PR #217 merged Dec 3: Add the LINES note and See also regex(7) to --help |
| 2026-12-03 15:20 | `6730f7f` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.6% | 64.9% | PR #218 merged Dec 3: README fixes before going public: CI wording, harness example, and file map |
| 2026-12-03 15:25 | `eb9fe16` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.6% | 64.9% | PR #219 merged Dec 3: Drop the internal CI tool name from the Cargo.toml description |
| 2026-12-03 15:31 | `9aaadab` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.7% | 64.9% | PR #220 merged Dec 3: Remove the unused read_file placeholder from src/io.rs |
| 2026-12-03 17:38 | `e96988e` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.7% | 64.9% | PR #226 merged Dec 3: AGENTS.md: never edit SCOREBOARD.md |
| 2026-12-04 19:16 | `f246394` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.7% | 64.9% | PR #228 merged Dec 4: Add a [site] section to repo-index.toml |
| 2026-12-26 16:55 | `f42bdff` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.7% | 64.9% | PR #230 merged Dec 26: Give ed-rs a public first screen and a license file GitHub can detect |
| 2026-12-26 19:24 | `9653d7c` | 138 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 78.7% | 64.9% | PR #231 merged Dec 26: Update the AGENTS.md seat map for the src subfolders |
| 2026-12-26 19:48 | `2b7c469` | 142 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 76.7% | 63.1% | PR #232 merged Dec 26: Save the buffer to ed.hup on SIGHUP, like GNU ed |
| 2026-12-26 20:07 | `595e992` | 142 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 76.7% | 63.1% | PR #233 merged Dec 26: Handle SIGINT like GNU ed: print ? and return to the prompt |
| 2026-12-26 22:57 | `213ab42` | 142 pass | clean | RED | 20/20 | 243/243 | 84.2% | 67.4% | 76.7% | 63.1% | PR #234 merged Dec 26: Build GNU ed 1.22.6 from its tarball in the Containerfile |
| 2026-12-27 08:43 | `33b6dbc` | 142 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 76.7% | 63.1% | PR #235 merged Dec 27: Check the GNU ed version and allow a GNU_ED path in check.sh |
| 2026-12-31 22:42 | `f0d5085` | 142 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 76.7% | 63.1% | PR #241 merged Dec 31: Point Bee Hive OSS link to beehiveoss.org |
| 2027-01-01 13:46 | `4f8bc89` | 142 pass | clean | green | 20/20 | 243/243 | 84.2% | 67.4% | 76.7% | 63.1% | PR #243 merged Jan 1: Add GPL-3.0-or-later license to [site] in repo-index.toml |

## Upstream C bugs fixed

Bugs in the original C tool (the same pinned GNU version as the table
above) that this Rust port has fixed. A bug counts only when a test
fails on the real GNU tool and passes on the Rust port. Link the
upstream bug report when one exists. Rows are only ever added at the
bottom, never edited or removed.

Count so far: 0.

The empty or trailing-slash filename bug (#180) is fixed in GNU ed 1.22.5,
so against a 1.22.6 yardstick it is normal parity work and does not count
as an upstream C bug.

| Date (CT) | Commit | GNU version | Bug | Proof test | Upstream report |
|---|---|---|---|---|---|
