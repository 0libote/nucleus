#!/usr/bin/env bash
set -euo pipefail

channel=${1:?expected main, nightly or stable}
destination=${2:?expected absolute path to installed binary}
[[ $destination == /* && -x $destination ]]
work=$(mktemp -d "$(dirname "$destination")/.nucleus-update.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT

case "$channel" in
  main)
    [[ $(git branch --show-current) == main ]]
    git diff --quiet HEAD --
    git pull --ff-only origin main
    shift 2
    cargo build --locked --release "$@"
    install -m 755 target/release/nucleus "$work/nucleus"
    ;;
  nightly|stable)
    case "$(uname -m)" in
      x86_64) arch=amd64 ;;
      aarch64) arch=arm64 ;;
      *) exit 1 ;;
    esac
    cd "$work"
    repo=https://github.com/0libote/nucleus/releases
    label=nightly
    base=$repo/download/nightly
    if [[ $channel == stable ]]; then
      base=$repo/latest/download
      label=$(curl -fsSL "$base/VERSION")
      label=${label#v}
      [[ $label =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
    fi
    curl -fsSL "$base/SHA256SUMS" -o SHA256SUMS
    archive=nucleus-$label-linux-$arch.tar.gz
    curl -fsSL "$base/$archive" -o "$archive"
    awk -v file="$archive" '$2 == file {print $1 "  " file}' SHA256SUMS | sha256sum --check --strict
    tar -xzf "$archive" nucleus
    chmod 755 nucleus
    ;;
  *) exit 1 ;;
esac
"$work/nucleus" --version
mv -fT "$work/nucleus" "$destination"
