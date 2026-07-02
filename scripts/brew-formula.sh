#!/usr/bin/env bash
# Generate the Homebrew formula for cfi from a release's SHA256SUMS.
#
# Usage: TAG=v1.0.0 REPO=kjj6198/cloudflare-images-cli scripts/brew-formula.sh path/to/SHA256SUMS
#
# Writes the formula to stdout.
set -euo pipefail

TAG="${TAG:?TAG is required (e.g. v1.0.0)}"
REPO="${REPO:?REPO is required (e.g. owner/name)}"
SUMS="${1:?path to SHA256SUMS is required}"

VERSION="${TAG#v}"
BASE="https://github.com/${REPO}/releases/download/${TAG}"

sha_for() {
  local needle="$1" line
  line="$(grep -- "$needle" "$SUMS")" || {
    echo "error: no checksum for '$needle' in $SUMS" >&2
    exit 1
  }
  awk '{print $1}' <<<"$line"
}

darwin_arm="$(sha_for aarch64-apple-darwin)"
linux_arm="$(sha_for aarch64-unknown-linux-gnu)"
linux_x86="$(sha_for x86_64-unknown-linux-gnu)"

cat <<EOF
class Cfi < Formula
  desc "Small CLI to manage Cloudflare Images"
  homepage "https://github.com/${REPO}"
  version "${VERSION}"
  license "MIT"

  on_macos do
    on_arm do
      url "${BASE}/cfi-${TAG}-aarch64-apple-darwin.tar.gz"
      sha256 "${darwin_arm}"
    end
  end

  on_linux do
    on_arm do
      url "${BASE}/cfi-${TAG}-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "${linux_arm}"
    end
    on_intel do
      url "${BASE}/cfi-${TAG}-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "${linux_x86}"
    end
  end

  def install
    bin.install "cfi"
  end

  test do
    system "#{bin}/cfi", "--version"
  end
end
EOF
