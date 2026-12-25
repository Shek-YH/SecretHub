#!/usr/bin/env bash
# Local development installation: one launchable macOS app, no release upload.
# Keep only the installed app; the previous bundle is retained only until installation succeeds.
set -euo pipefail
[[ "$(uname -s)" = Darwin ]] || { echo "macOS only"; exit 1; }
REPO="$(cd "$(dirname "$0")/.." && pwd)"
INSTALL="/Applications/SecretHub.app"
TARGET="${CARGO_TARGET_DIR:-$REPO/target}"
[[ "$TARGET" = /* ]] || TARGET="$REPO/$TARGET"
BUNDLE="$TARGET/release/bundle/macos/SecretHub.app"
LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
bundle_id() { /usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$1/Contents/Info.plist"; }
[[ "${1:-}" = "--install-built" ]] || {
  cd "$REPO"
  CARGO_TARGET_DIR="$TARGET" npm --prefix apps/desktop run tauri -- build --bundles app --config '{"bundle":{"createUpdaterArtifacts":false}}'
}
[[ "$(bundle_id "$BUNDLE")" = com.secrethub.desktop ]] || exit 1
if pgrep -x secrethub-desktop >/dev/null; then
  echo "Quit SecretHub before installing; its vault data will not be modified."
  exit 1
fi
stage="$(mktemp -d /Applications/.SecretHub-stage.XXXXXX)"
trap 'rmdir "$stage" 2>/dev/null || true' EXIT
ditto "$BUNDLE" "$stage/SecretHub.app"
codesign --verify --deep --strict "$stage/SecretHub.app"
if [[ -e "$INSTALL" ]]; then
  [[ "$(bundle_id "$INSTALL")" = com.secrethub.desktop ]] || exit 1
  "$LSREGISTER" -u "$INSTALL" || true
  mv "$INSTALL" "$stage/previous.app.disabled"
fi
if ! mv "$stage/SecretHub.app" "$INSTALL"; then
  [[ ! -e "$stage/previous.app.disabled" ]] || mv "$stage/previous.app.disabled" "$INSTALL"
  exit 1
fi
"$LSREGISTER" -u "$BUNDLE" || true
"$LSREGISTER" -f "$INSTALL"
# Only remove the verified build bundle and previous app after the new install
# has passed signature verification. Neither path contains the external vault.
codesign --verify --deep --strict "$INSTALL"
rm -rf -- "$BUNDLE" "$stage/previous.app.disabled"
echo "Installed exactly one launchable app: $INSTALL"
