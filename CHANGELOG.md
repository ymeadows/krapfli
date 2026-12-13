# Changelog

Notable changes to krapfli are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project aims to follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html) once it reaches 1.0. Before 1.0, a
minor version may change behavior or options.

Security fixes are listed under a "Security" heading in plain language.

## Unreleased

### Added

- The `krapfli` command: an ultra-high-effort Brotli encoder that emits standard RFC 7932
  streams, with effort presets 1, 5, 10, 100, and 1000.
- `--recompress`, which shrinks an existing Brotli stream without the original file.
- Guarantees checked on every run: the output decodes to the input and is never larger than
  stock `brotli -q 11`.
- Resource controls: `--threads`, `--time-limit`, and `--memory-limit`.
- `--stats-json` for machine-readable statistics.
- npm packages for build tools under `integrations/` (Node API, Vite plugin, webpack plugin),
  with guides in `docs/integrations/`.
