#!/bin/zsh
# Build VectorAI.app (VectorCraft, the AdzimKraf fork, with Adzim's panel) and install it, so it shows in Spotlight
# and Launchpad.
#   adzim/make_app.sh [--skip-build] [--dest /Applications] [--client]
# --client: "VectorAI (Client)", the AiClient build given to clients (Claude only, its own data folder and port 7996,
# updates from the public release repo), installed beside VectorAI to try it on the Mac; clients get the Windows build
# (adzim/build-client-part.ps1, called by filmcraft-adzim's adzim/build-client.ps1).
# Signed ad hoc: for this Mac only. Low parallelism, for an 8 GB Mac.
set -e
ROOT=${0:A:h:h}
SKIP=0; DEST=/Applications; CLIENT=0
while (( $# )); do
  case $1 in --skip-build) SKIP=1;; --dest) DEST=$2; shift;; --client) CLIENT=1;; *) echo "unknown argument: $1"; exit 2;; esac; shift
done
cd "$ROOT"
(( SKIP )) || CARGO_BUILD_JOBS=2 cargo build --release -p vectorcraft -p vectorcraft-cli
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
SHA=$(git rev-parse HEAD)
NAME=VectorAI; BUNDLE_ID=my.adzim.vektorkraf
(( CLIENT )) && NAME="VectorAI (Client)" && BUNDLE_ID=my.adzim.aiclient.vector
UPDATE_URL=https://raw.githubusercontent.com/Adzimmm/aiclient-releases/main/latest.json
# the AiClient version (the release repo's latest.json compares against it); the Windows build is given it with -Version
AI_VERSION=${AICLIENT_VERSION:-1.0}
WORK=$ROOT/target/vektorkraf-app; APP="$WORK/$NAME.app"
rm -rf "$WORK"; mkdir -p "$APP"/Contents/{MacOS,Resources/adzim}

# the launcher (opens the control channel for Adzim) is the bundle's executable; it execs the engine
cp target/release/vectorcraft "$APP/Contents/MacOS/vektorkraf-engine"
cp adzim/app-launcher.zsh "$APP/Contents/MacOS/$NAME"
(( CLIENT )) && sed -i '' "s|^CLIENT_NAME=\"\"|CLIENT_NAME=\"$NAME\"|" "$APP/Contents/MacOS/$NAME"
chmod 755 "$APP/Contents/MacOS/$NAME"
cp target/release/vectorcraft-cli "$APP/Contents/MacOS/vectorcraft-cli"
cp adzim/{kraf_otak.py,VEKTORKRAF.md} "$APP/Contents/Resources/adzim/"
# CFBundleIconFile is the name; a client build has its own icon, with a red CLIENT ribbon (adzim/brand/make_client_icon.py),
# in the Dock while it runs too (Resources/adzim/app-icon.png, read by main.rs)
if (( CLIENT )); then
  cp adzim/brand/VectorAI-Client.icns "$APP/Contents/Resources/$NAME.icns"
  cp adzim/brand/vectorai-client-512.png "$APP/Contents/Resources/adzim/app-icon.png"
else
  cp adzim/brand/VectorAI.icns "$APP/Contents/Resources/$NAME.icns"
fi
cp NOTICE LICENSE-MIT LICENSE-APACHE "$APP/Contents/Resources/"
BUILD_JSON="{\"version\": \"$VERSION\", \"commit\": \"$SHA\", \"branch\": \"$(git rev-parse --abbrev-ref HEAD)\", \"repo\": \"$ROOT\", \"built\": \"$(date -u +%Y-%m-%dT%H:%M:%SZ)\""
print -r -- "$BUILD_JSON}" > "$APP/Contents/Resources/adzim-build.json"
# the panel's build.json: a client build's name, port, engine, update check and AiClient version
if (( CLIENT )); then
  print -r -- "$BUILD_JSON, \"pai_version\": \"$AI_VERSION\", \"client\": true, \"app_name\": \"$NAME\", \"update_url\": \"$UPDATE_URL\", \"port\": 7996, \"engine\": \"vektorkraf-engine\"}" > "$APP/Contents/Resources/adzim/build.json"
else
  print -r -- "$BUILD_JSON, \"client\": false, \"app_name\": \"$NAME\", \"port\": 7994, \"engine\": \"vektorkraf-engine\"}" > "$APP/Contents/Resources/adzim/build.json"
fi
python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "$APP/Contents/Resources/adzim/build.json"
# What's New (the app bar's button): this branch's own commits, newest first, without the merges of upstream
git log --first-parent --no-merges -40 --date=short --format='%ad%x09%s' | python3 -c '
import json, sys
changes = [dict(zip(("date", "subject"), l.rstrip("\n").split("\t", 1))) for l in sys.stdin if "\t" in l]
print(json.dumps({"version": sys.argv[1], "commit": sys.argv[2], "built": sys.argv[3], "changes": changes}, ensure_ascii=False))
' "$VERSION" "$SHA" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$APP/Contents/Resources/adzim/whats-new.json"

# VectorCraft's Info.plist, as VektorKraf. Its document types are imported rather than exported, so VectorCraft.app
# keeps owning them if it is installed too.
sed -e "s/@VERSION@/$VERSION/g" -e "s/@SHORT_VERSION@/${VERSION%%-*}/g" -e "s/@BUILD_SHA@/$SHA/g" \
    -e "s|<string>ai.storyteller.vectorcraft</string>|<string>$BUNDLE_ID</string>|" \
    -e "s|<string>VectorCraft</string>|<string>$NAME</string>|g" \
    -e 's|Copyright © the VectorCraft authors.|VectorAI (AdzimKraf), built on VectorCraft © the VectorCraft authors.|' \
    -e 's|UTExportedTypeDeclarations|UTImportedTypeDeclarations|' \
    packaging/macos/Info.plist.in > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" >/dev/null
printf 'APPL????' > "$APP/Contents/PkgInfo"
xattr -cr "$APP"
codesign --force --sign - "$APP/Contents/MacOS/vectorcraft-cli"
codesign --force --sign - --entitlements packaging/macos/entitlements.plist "$APP/Contents/MacOS/vektorkraf-engine"
codesign --force --sign - --entitlements packaging/macos/entitlements.plist "$APP"
codesign --verify --strict "$APP"

[[ -d "$DEST/$NAME.app" ]] && rm -rf "$DEST/$NAME.app"
ditto "$APP" "$DEST/$NAME.app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST/$NAME.app"
echo "Installed $DEST/$NAME.app ($VERSION, ${SHA:0:7})"
(( CLIENT )) && exit 0
# the app was renamed from VektorKraf: the old one goes to the Trash (its settings and chats stay, in the same data folder)
if [[ -d "$DEST/VektorKraf.app" ]] && pgrep -f "$DEST/VektorKraf.app/" >/dev/null; then
  echo "The old $DEST/VektorKraf.app is still open: close it, then move it to the Trash"
elif [[ -d "$DEST/VektorKraf.app" ]]; then
  osascript -e "tell application \"Finder\" to delete POSIX file \"$DEST/VektorKraf.app\"" >/dev/null 2>&1 || mv "$DEST/VektorKraf.app" ~/.Trash/
  echo "Moved the old $DEST/VektorKraf.app (old name) to the Trash"
fi
