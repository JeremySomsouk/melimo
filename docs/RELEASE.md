# v0.5.0 release

Version 0.5.0 adds repeat modes, live queue shuffle and clear, named saved
queues, inline list filtering, combined Deezer + Invidious search, search
pagination, Invidious next-track preparation, Deezer MP3 `Range` seeking,
codec/readiness status in the player, `[ui]`/`[playback]` config defaults,
optional mouse support, and macOS CI + automated release workflows. See
[the changelog](../CHANGELOG.md).

---

# v0.4.0 release preparation

Version 0.4.0 updates the player, queue and command interface. The package is
prepared on the release branch. See [the changelog](../CHANGELOG.md) for features.

## Validation

- macOS arm64, Rust 1.99.0. Formatting, strict Clippy and a locked release build
  passed. The optimized binary reports `Mélimo 0.4.0`.
- A real terminal running `--mock` exercised Unicode search, contextual commands,
  queue reordering, previous/next navigation, persistence across launches, a
  40×18 resize, and terminal restoration on exit.
- File-backed tests cover metadata-only round trips, duplicates, invalid data
  and preservation of an existing snapshot after a failed save.
- Run `cargo test --locked` with local TCP listeners available for the provider
  HTTP fixtures. This macOS sandbox blocks those listeners.
- Hardware acceptance remains open. With an audio output attached, exercise
  two consecutive tracks, previous/next and paused seeking on macOS and Linux.
  With an authorized provider, check that reordering the next track during
  playback follows the new queue order.

---

# v0.3.0 release preparation

Package: **0.3.0**. No release tag or publication yet.

## Included features

- Persistent lazy audio output shared by successive tracks and seek restarts.
- Next-track Deezer preparation: one 32 × 2048-byte encoded channel, with
  backpressure and continuation of the same response on promotion.
- Queue-sensitive cancellation and isolated preparation failures.
- Bounded recycling of 4096-sample PCM buffers using a nonblocking return channel.

## Local validation (2026-10-04)

- Rust/Cargo 1.99.0 via the environment's `stable` toolchain (the separately
  named pinned toolchain had an incomplete Cargo installation).
- Formatting, strict Clippy and locked tests passed: 89 automated tests;
  five manual/device tests ignored by default.
- Locked release build passed; release binary reports `Mélimo 0.3.0`.
- MP3, AAC, prepared promotion/pause/gain and output-reuse/recovery tests passed against ALSA's null output.
  This validates the device API path, not audible playback or real unplug events.
- Live Deezer/macOS acceptance and before/after CPU/memory/latency measurements
  remain pending. No numerical performance gain is asserted.

## Acceptance before publication

1. Run formatting, strict Clippy, locked tests and locked release build.
2. Verify `melimo --version` reports 0.3.0.
3. With an authorized Deezer account, play a queue and check transitions, pause,
   seek while paused, rapid next-track actions, stop, queue replacement and login refresh.
4. Check preparation failures do not interrupt current playback; retry the next
   track normally. Check unplugged output recovery on the next playback attempt.
5. Compare CPU, peak memory and end-to-next-audio latency against the parent commit
   on the same machine and network. Record observations without account data.
6. Validate macOS and Linux real audio before tagging `v0.3.0`.

Automated tests use synthetic bytes and generated tones. Device tests are ignored
unless an audio device is available. Live Deezer acceptance and performance gains
must not be claimed from synthetic tests alone. No sample-exact gapless promise.
Invidious live availability is experimental and is not a release gate.

---

# v0.2.0 release preparation

Package: **0.2.0**. Source preparation only; no release tag or publication yet.

## Included features

- Anonymous Invidious audio player alongside Deezer, with shared transport and
  provider-aware queues.
- Automatic HTTPS instance discovery, ten-minute candidate cache, bounded audio
  throughput sampling and pre-playback fallback.
- `melimo --invidious` works without manual instance configuration. Optional
  settings use `[invidious]`; older provider flags and sections must be migrated.

## Validation

The Invidious feature snapshot passed formatting, strict Clippy, 77 automated
tests and the release build; 3 manual/device tests were ignored.
Evidence: https://github.com/JeremySomsouk/Melimo/actions/runs/36164352583

The prepared 0.2.0 version and documentation snapshot still needs its own CI run.

Before publication:
1. Run formatting, strict Clippy, locked tests and locked release build.
2. Check `melimo --version` reports 0.2.0.
3. Verify live discovery, search, audible playback, pause, seek, queue behavior and
   instance failures from the listener's network.
4. Repeat the Deezer smoke test with an authorized account.
5. Review the dependency audit and final release notes, then tag `v0.2.0`.

Public-instance availability and live audio remain unverified. AAC-LC/M4A recorded
audio is supported; Opus-only streams, live video and video rendering are outside
this release. Throughput measures sampled delivery, not maximum instance capacity.
Errors after playback begins require retry; incompatible streams are not spliced.

---

# v0.1.0 release validation

Package: **0.1.0**. Release notes finalized on 2026-09-24.
Tag creation and public publication are separate from source preparation.

## Completed review

- Formatting, strict Clippy, 59 automatic tests, optimized build.
- Synthetic dark/light/monochrome rendering; visual inspection of player, queue and
  Discover at compact and normal sizes. The 40x18 player prioritizes the active
  lyric over credits; metadata may truncate when space is limited.
- PTY mock-mode navigation, resize, clean exit and terminal restoration.
- Generated MP3 decoding, seek sample skipping, pause/queue state and stale-event
  rejection. End-to-end generated-tone playback passed with an ALSA **null** sink;
  this validates the pipeline, not audible quality on physical hardware.
- HTTP security tests cover authentication, redirect refusal, credential scoping,
  bounded responses, media-host validation, favorite calls and lyric parsing.
- Login replacement preserves the previous session on failure. Storage is written
  only after successful authentication and refuses unsafe credential paths/files.
- CLI tests disable stored-credential access, so they cannot use a developer's login.

## Performance notes

Measured locally using optimized synthetic render tests, 100 frames per case:

| View | 100x30 median | 100x30 p95 |
| --- | ---: | ---: |
| Discover | 0.268 ms | 0.427 ms |
| Player with lyrics | 0.198 ms | 0.439 ms |
| Queue, 1,000 tracks | 1.118 ms | 1.686 ms |

These are TestBackend render timings, not network latency, audio latency or a
hardware guarantee. Idle PTY sampling and the redraw regression test check that
unchanged playback ticks do not force redundant frames. A 2.01-second idle mock
PTY sample produced zero output bytes and 0.00 CPU seconds at process tick precision. Millisecond playback state
is still updated; visible elapsed seconds, state changes and lyric-line transitions
trigger redraws. Pause/volume synchronization remains on the existing 100 ms worker
loop. Seeking re-downloads and decodes from the start, so later seeks can buffer.
Metadata operations share a session mutex; slow provider responses can delay other
metadata/stream-start requests, while the UI and ongoing audio remain separate.

## Privacy review scope

The review examined 18 commits reachable from main, 114 unique file blobs, current
refs, and 13 available CI job logs at the starting revision. There were no issues,
PRs, releases or additional refs. Binary fixture: generated tone, not service audio.
Pattern checks found no ARL, GitHub token, AWS access-key or private-key material.
The protocol stripe constant is public protocol data, not an account credential.

The public source history is prepared as a single root commit using the maintainer's
GitHub noreply identity. Earlier development history contained private metadata
and is excluded from that commit. Rewriting a branch does not purge hosted caches
or old CI logs; those must be reviewed before changing repository visibility.
Automated scanning is bounded evidence, not proof of absence of every possible secret.

OSV querybatch checked all 279 registry package versions in Cargo.lock during this
review and returned no vulnerability IDs. Re-run an up-to-date dependency audit
before publishing. No known-vulnerability result is a guarantee of secure code.

## Live acceptance

The maintainer confirmed live testing of main on 2026-09-24. This is maintainer
acceptance, not an independently observed run; detailed platform coverage was not
recorded. No credentials, account responses or listening details are retained.

For subsequent releases, repeat these checks:

1. Run `melimo --check-auth`, then `melimo` with your own authorized account.
2. Play a track with synchronized lyrics: verify audible playback, line progression,
   pause/resume, volume/mute and backward/forward seeks; confirm queue preservation.
3. Check a track without synchronized lyrics: plain/unavailable fallback must keep
   playback working. Stop, replace a track and seek rapidly; obsolete lyrics/events
   must not replace the current track's state.
4. Browse/search during playback; disconnect/reconnect the network and verify safe
   errors, explicit next-track recovery and clean terminal exit.
5. Inspect dark/light/mono on Linux/macOS terminals with a real device. Record only
   pass/fail and generic platform details, never account data or private track lists.

## Publication

1. Verify the final single-root-commit tree, noreply author/committer identity and
   all advertised branches/tags. Keep any development-history backup private.
2. Re-run the dependency audit and review hosted CI logs/assets. Rewriting main
   does not guarantee removal of cached or unreachable commits on GitHub; resolve
   retained-history exposure before making the existing repository public.
3. Tag `v0.1.0` on the validated snapshot and create the release from CHANGELOG.
   The initial release can be source-only; do not promise untested platform binaries.
