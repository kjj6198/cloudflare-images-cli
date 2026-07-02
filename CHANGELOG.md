# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.1] - 2026-07-03

### Added

- Homebrew tap ([kjj6198/homebrew-tap](https://github.com/kjj6198/homebrew-tap))
  with `brew install kjj6198/tap/cfi`
- Release automation that regenerates and commits the Homebrew formula on every
  tagged release

## [1.0.0] - 2026-07-03

### Added

- `cfi login` with interactive prompts, credential verification against the
  Cloudflare API, and secure storage in `~/.config/cfi/config.toml`
- `cfi upload` (file or `--url` remote fetch, `--id`, `--metadata`,
  `--require-signed-urls`)
- `cfi list` with box-drawing table output, pagination, and `--creator` filter
- `cfi get`, `cfi update`, `cfi delete`, `cfi download`, `cfi stats`,
  `cfi whoami`
- `cfi url` for building delivery URLs, including custom delivery domains
  (`--delivery-domain` / `CF_IMAGES_DELIVERY_DOMAIN`)
- Global `--json` flag for raw API output
- Environment variable overrides (`CF_ACCOUNT_ID`, `CF_IMAGES_API_TOKEN`,
  `CF_IMAGES_ACCOUNT_HASH`) for CI use
- Size-optimized release builds (~2 MB binary)
- Cross-platform CI (Linux, macOS, Windows) and release automation for
  macOS (arm64) and Linux (x86_64/arm64) binaries

[1.0.1]: https://github.com/kjj6198/cloudflare-images-cli/releases/tag/v1.0.1
[1.0.0]: https://github.com/kjj6198/cloudflare-images-cli/releases/tag/v1.0.0
