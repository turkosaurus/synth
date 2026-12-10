#!/usr/bin/env bash
# Installs the latest stable synth for this machine:
#
#   curl -fsSL https://raw.githubusercontent.com/turkosaurus/synth/main/install.sh | bash
#
# Downloads the release archive, checks it against the sha256 digest GitHub
# recorded on upload, and runs `synth install`, which copies the binary to
# $XDG_BIN_HOME or ~/.local/bin. Arguments are passed to `synth install`.
# Needs bash 3.2 or later (macOS ships 3.2), curl, tar, and sha256sum or
# shasum.

repo=turkosaurus/synth
api="https://api.github.com/repos/$repo/releases/latest"
downloads="https://github.com/$repo/releases/download"
bin=synth
asset_prefix="$bin-"
asset_suffix=.tar.gz
# the release target built for each uname -s/uname -m
linux_x86_64=x86_64-unknown-linux-gnu
darwin_arm64=aarch64-apple-darwin

fail() {
    echo "install.sh: $*" >&2
    exit 1
}

case "$(uname -s)/$(uname -m)" in
Linux/x86_64) target=$linux_x86_64 ;;
Darwin/arm64) target=$darwin_arm64 ;;
*) fail "no release is built for $(uname -s) $(uname -m)" ;;
esac
asset="$asset_prefix$target$asset_suffix"

if ! tmp=$(mktemp -d); then
    fail "cannot make a temporary folder"
fi
trap 'rm -rf "$tmp"' EXIT

# HTTPS only, redirects included
get() {
    curl -fsSL --proto =https --proto-redir =https "$@"
}

if ! get -o "$tmp/release.json" "$api"; then
    fail "cannot read the latest release"
fi

# the API prints one key per line, and an asset's name comes before its digest
if ! tag=$(sed -n 's/^  "tag_name": "\(.*\)",$/\1/p' "$tmp/release.json"); then
    fail "cannot read the latest release's tag"
fi
if ! want=$(awk -v asset="$asset" '
    $0 ~ "\"name\": \"" asset "\"" { found = 1 }
    found && /"digest": "sha256:/ {
        sub(/.*"sha256:/, ""); sub(/".*/, ""); print; exit
    }
' "$tmp/release.json"); then
    fail "cannot read the latest release's digests"
fi
[ -n "$tag" ] || fail "the latest release has no tag"
[ -n "$want" ] || fail "$tag has no sha256 digest for $asset"

if ! get -o "$tmp/$asset" "$downloads/$tag/$asset"; then
    fail "cannot download $asset from $tag"
fi

if command -v sha256sum >/dev/null; then
    sum=(sha256sum)
elif command -v shasum >/dev/null; then
    sum=(shasum -a 256)
else
    fail "needs sha256sum or shasum to check the download"
fi
if ! line=$("${sum[@]}" "$tmp/$asset"); then
    fail "cannot hash $asset"
fi
got=${line%% *}
[ "$got" = "$want" ] || fail "$asset sha256 is $got, expected $want"

if ! tar -xzf "$tmp/$asset" -C "$tmp"; then
    fail "cannot unpack $asset"
fi
if ! "$tmp/$bin" install "$@"; then
    fail "synth install failed"
fi
