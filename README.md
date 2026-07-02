# cfi — Cloudflare Images CLI

A small Rust CLI to manage [Cloudflare Images](https://developers.cloudflare.com/images/): upload, list, inspect, update, download, and delete images from the terminal.

```
$ cfi upload ./photo.jpg --metadata author=kalan
Uploaded successfully.
ID:          2cdc28f0-017a-49c4-9ed7-87056c83901
Filename:    photo.jpg
Uploaded:    2026-07-02T10:00:00.123Z
Signed URLs: false
Variants:
  https://imagedelivery.net/<account-hash>/2cdc28f0-017a-49c4-9ed7-87056c83901/public
```

## Installation

### Homebrew (macOS / Linux)

```sh
brew install kjj6198/tap/cfi
```

### Prebuilt binaries

Download the archive for your platform from the
[releases page](https://github.com/kjj6198/cloudflare-images-cli/releases),
verify it against `SHA256SUMS`, and place `cfi` on your `PATH`.

### From source

Requires a Rust toolchain (install via [rustup](https://rustup.rs)).

```sh
cargo install --path .
```

This builds and installs the `cfi` binary into `~/.cargo/bin`.

## Setup

You need three values from the Cloudflare dashboard:

| Value | Where to find it |
|---|---|
| Account ID | Dashboard → any zone → right sidebar, or the URL after `dash.cloudflare.com/` |
| API token | Dashboard → My Profile → API Tokens → Create Token → custom token with the `Cloudflare Images: Edit` permission |
| Account hash | Dashboard → Images → Developer Resources (used only to build `imagedelivery.net` URLs; optional) |
| Custom delivery domain | Your Cloudflare Images custom domain, such as `image.kalan.dev` (optional) |

Then run:

```sh
cfi login
```

You will be prompted for each value (the token prompt hides input). Non-interactive setup is also supported:

```sh
cfi login \
  --account-id <ACCOUNT_ID> \
  --api-token <TOKEN> \
  --account-hash <HASH> \
  --delivery-domain image.kalan.dev
```

`login` verifies the credentials against the Cloudflare API before saving. Nothing is written if verification fails; pass `--no-verify` to skip the check (e.g. when offline).

### Where credentials are stored

Credentials are saved to `~/.config/cfi/config.toml` (`$XDG_CONFIG_HOME/cfi/config.toml` if `XDG_CONFIG_HOME` is set). The directory is created with mode `700` and the file with mode `600`, so only your user can read the token.

```toml
account_id = "..."
api_token = "..."
account_hash = "..."
delivery_domain = "image.kalan.dev"
```

### Environment variables

Environment variables override the config file, which makes the CLI usable in CI without a config file at all:

| Variable | Overrides |
|---|---|
| `CF_ACCOUNT_ID` | `account_id` |
| `CF_IMAGES_API_TOKEN` | `api_token` |
| `CF_IMAGES_ACCOUNT_HASH` | `account_hash` |
| `CF_IMAGES_DELIVERY_DOMAIN` | `delivery_domain` |

Check what is currently configured (the token is masked, no network calls):

```sh
cfi whoami
```

## Usage

Every command accepts `--json` to print the raw Cloudflare API result instead of human-readable output — useful for piping into `jq`.

### Upload

```sh
# Upload a local file
cfi upload ./photo.jpg

# Upload from a remote URL instead of a local file
cfi upload --url https://example.com/photo.jpg

# Custom ID, metadata, and signed-URL protection
cfi upload ./photo.jpg \
  --id hero-banner \
  --metadata author=kalan --metadata env=prod \
  --require-signed-urls
```

`--metadata` is repeatable and takes `KEY=VALUE` pairs (values may contain `=`).

### List

```sh
cfi list
cfi list --page 2 --per-page 100
cfi list --creator user-42     # filter by the creator field
cfi list --json | jq '.images[].id'
```

The default human-readable output is a box table:

```text
┌───────┬──────────────────────┬───────────┬────────┐
│ ID    │ UPLOADED             │ FILENAME  │ SIGNED │
├───────┼──────────────────────┼───────────┼────────┤
│ img-1 │ 2026-07-02T10:00:00Z │ photo.jpg │ false  │
└───────┴──────────────────────┴───────────┴────────┘
```

### Get / Download

```sh
# Show details for one image
cfi get <IMAGE_ID>

# Download the original bytes
cfi download <IMAGE_ID> -o photo.jpg
```

### Update

Update metadata (replaces the existing metadata object) or toggle signed URLs:

```sh
cfi update <IMAGE_ID> --metadata author=someone-else
cfi update <IMAGE_ID> --require-signed-urls true
```

### Delete

```sh
cfi delete <IMAGE_ID>
```

### Delivery URLs and stats

```sh
# Print a delivery URL. A custom delivery domain is preferred when configured;
# otherwise this uses imagedelivery.net and requires the account hash.
cfi url <IMAGE_ID>                     # default "public" variant
cfi url <IMAGE_ID> --variant thumbnail
cfi url 0ed22d7f-cd7d-41a1-ae20-e62185244a00 --variant normal
# https://image.kalan.dev/0ed22d7f-cd7d-41a1-ae20-e62185244a00/normal

# Account-level usage
cfi stats
```

## API reference

The CLI talks to the [Cloudflare Images v1 API](https://developers.cloudflare.com/api/resources/images/):

| Command | Request |
|---|---|
| `upload` | `POST /accounts/{account_id}/images/v1` (multipart `file` or `url`) |
| `list` | `GET /accounts/{account_id}/images/v1` |
| `get` | `GET /accounts/{account_id}/images/v1/{id}` |
| `download` | `GET /accounts/{account_id}/images/v1/{id}/blob` |
| `update` | `PATCH /accounts/{account_id}/images/v1/{id}` |
| `delete` | `DELETE /accounts/{account_id}/images/v1/{id}` |
| `stats` | `GET /accounts/{account_id}/images/v1/stats` |

## Development

```sh
cargo build
cargo test            # unit tests + end-to-end CLI tests against a mock HTTP server
cargo clippy --all-targets -- -D warnings
cargo fmt --all
```

The integration tests (`tests/cli.rs`) run the real `cfi` binary against an [httpmock](https://crates.io/crates/httpmock) server, so no Cloudflare account or network access is needed.

Two environment variables exist for testing and are not needed in normal use:

- `CFI_API_BASE` — override the Cloudflare API base URL (default `https://api.cloudflare.com/client/v4`)
- `CFI_CONFIG_DIR` — override the config directory (default `~/.config/cfi`)

### Releasing

1. Bump `version` in `Cargo.toml` (run `cargo check` to refresh `Cargo.lock`)
   and add a `CHANGELOG.md` entry.
2. Merge to `main`, then tag and push:

   ```sh
   git tag vX.Y.Z && git push origin vX.Y.Z
   ```

   The release workflow builds macOS (arm64) and Linux (x86_64/arm64)
   binaries, publishes a GitHub release with `SHA256SUMS`, and regenerates
   `Formula/cfi.rb` in
   [kjj6198/homebrew-tap](https://github.com/kjj6198/homebrew-tap) via
   `scripts/brew-formula.sh`.

   The formula bump requires a `HOMEBREW_TAP_TOKEN` repository secret — a
   fine-grained PAT with `contents: read and write` on the tap repo. Without
   it, that step is skipped and the formula must be updated manually.

### Project layout

```
src/
  main.rs      command dispatch and login prompts
  cli.rs       clap argument definitions, metadata parsing
  config.rs    credential storage (~/.config/cfi/config.toml) and env overrides
  api.rs       Cloudflare Images API client
  output.rs    human-readable and JSON output
tests/
  cli.rs       end-to-end CLI tests against a mock server
```

## License

MIT
