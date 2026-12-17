#!/bin/sh
# Starts what `cargo run` just built — after giving the app itself a signature
# that stays the same from one compile to the next.
#
# Why: macOS ties what it once allowed an app to do (Accessibility, Input
# Monitoring) to the app's signature. Without a signing certificate the linker
# signs ad hoc, which identifies exactly one compiled file, so every rebuild
# has to be allowed again. Signed with a certificate, the app is known by its
# identifier plus that certificate, and an allowance carries over.
#
# Wired up as the cargo "runner" for this project in src-tauri/.cargo/config.toml.
#
# Picks the first valid "Apple Development" or "Developer ID Application"
# identity in the keychain; REAI_CODESIGN_ID names another one.

case "$1" in
  */reai-board-alan) ;;
  *) exec "$@" ;;
esac

if [ -z "${REAI_CODESIGN_ID:-}" ]; then
  REAI_CODESIGN_ID="$(security find-identity -v -p codesigning 2>/dev/null |
    sed -nE 's/^.*"((Apple Development|Developer ID Application)[^"]*)".*/\1/p' |
    head -n 1)"
fi

if [ -n "$REAI_CODESIGN_ID" ]; then
  if ! codesign --force --identifier com.reai.board-alan --sign "$REAI_CODESIGN_ID" "$1" >/dev/null 2>&1; then
    echo "could not sign with \"$REAI_CODESIGN_ID\"; starting the app as it was built" >&2
  fi
fi

exec "$@"
