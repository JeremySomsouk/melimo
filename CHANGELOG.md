# Changelog

## 0.5.0 — 2026-12-21

- Add repeat modes (`Off`, `Queue`, `Track`) on `R`, live upcoming-queue shuffle
  on `S`, and non-stopping queue clear on `c`.
- Add named saved queues via `:save queue <name>` and `:load queue <name>` (or
  `:append saved queue <name>`), alongside the default slot.
- Add inline list filtering on `F` in Search, Playlists, and Queue views.
- Add combined Deezer + Invidious search (`All` on `P`) with concurrent fan-out
  and interleaved results, plus search pagination (`M` to load more results).
- Extend bounded next-track preparation to Invidious and surface codec, sample
  rate, repeat mode, and next-track readiness in the player view.
- Add HTTP `Range` byte-offset seeking on stripe-aligned Deezer MP3 streams with
  automatic fallback to decode-forward seeking when unsupported.
- Add `[ui]` (`theme`, opt-in `mouse`) and `[playback]` (`default_volume`,
  `seek_step_secs`, `auto_restore_queue`) sections in `config.toml`.
- Add optional mouse support (scroll lists, click rows, click progress bar to
  seek) when `[ui] mouse = true`.
- Expand CI to test both Linux and macOS and add an automated GitHub Release
  binary workflow for `v*` tags.

## 0.4.0 — Unreleased

- Redesign the keyboard-first player with contextual controls, ink and mint
  colors, a light theme, monochrome selection cues, and a responsive Up next
  view beside synchronized lyrics.
- Add a searchable command palette on `:` with actions for the current screen.
- Put a song next with `E`, reorder queued entries with `J` and `K`, and
  revisit up to 64 earlier tracks with `[`. Playing a single search result
  keeps the upcoming queue.
- Save one local queue and append it in a later session. The snapshot preserves
  provider identity, order and duplicates. Offline demo saves use a separate slot.
- Keep queue selection stable as playback advances or a background search finishes.
- Fix the macOS build by keeping the native audio stream on its owning thread
  while successive track workers share its mixer.

## 0.3.0 — Unreleased

- Keep one lazily opened audio output device per terminal session, with recovery
  on the next playback attempt after a device failure.
- Prepare the next Deezer track in a bounded 64 KiB encoded channel while the
  current track plays; reuse that response on promotion without downloading again.
- Cancel preparation on queue replacement, stop, login refresh and exit. Preparation
  errors remain isolated from the current track and fall back to a fresh attempt.
- Recycle decoded PCM buffers through a bounded, nonblocking channel.
- Focus release acceptance on Deezer; live Invidious availability is not a release gate.

## Earlier unreleased changes

- Require Rust 1.99 and pin development and CI to Rust 1.99.0.
- Deny compiler warnings in CI using Cargo's warning policy, alongside strict Clippy.
- Use Rust 1.98's stack-backed integer formatting for duration labels with one
  exactly sized output allocation.
- Parse each audio format's bitrate once when ranking available AAC streams.
- Require a single balanced bracket pair for bracketed lyric timestamps using
  `str::strip_circumfix`; continue accepting unbracketed timestamps.

## 0.2.0 — Unreleased

- Add anonymous Invidious audio search and AAC-LC/M4A streaming.
- Discover HTTPS API instances automatically, with a ten-minute in-memory cache.
- Compare bounded audio samples and continue playback from the fastest successful
  sampled instance; retry failed candidates before playback.
- Preserve optional explicit instances and support anonymous `melimo --invidious`.
- Use Invidious naming throughout the CLI, configuration and terminal interface.
  Existing provider settings must migrate to `[invidious]`.
- Carry provider identity through search results and mixed queues; `P` switches
  the search provider while shared playback controls remain available.
- Cover discovery filtering, search failover, audio throughput selection, exact
  probe continuation, decoder behavior and existing Deezer regressions.

Live public-instance acceptance is pending. Mid-stream errors require retry;
measured throughput is not a guarantee of maximum bandwidth.

## 0.1.0 — 2026-09-24

- Rust terminal player with Deezer search, discovery, playlists, favorites and Flow.
- Streaming-only MP3 playback, volume, mute, pause, seek, queue and shuffle.
- Line-synchronized lyrics with plain-text fallback and source credits.
- Dark, light and monochrome themes with compact keyboard controls.
- Optional authenticated login persistence and offline metadata demo.
- Bounded audio pipeline, redacted errors, restricted media endpoints and safer
  session-file handling.
- Reduced redundant redraws while preserving lyric-line transitions.

Initial source release for Linux and macOS. Windows is not a validated target.

Known limitations and validation: [release checklist](docs/RELEASE.md).
