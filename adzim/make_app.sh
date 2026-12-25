#!/bin/zsh
# Build VectorAI.app (VectorCraft, the AdzimKraf fork, with Adzim's panel) and install it, so it shows in Spotlight
# and Launchpad.
#   adzim/make_app.sh [--skip-build] [--dest /Applications] [--arch arm64|universal] [--stage DIR]
# --stage only leaves the finished app in DIR, for other Macs (adzim/installer/build-mac.sh): nothing is installed here.
# Signed ad hoc, for this Mac only, unless MACOS_SIGN_IDENTITY is set. Low parallelism, for an 8 GB Mac.
set -e
ROOT=${0:A:h:h}
SKIP=build; DEST=/Applications; ARCH=""; STAGE=""
while (( $# )); do
  case $1 in --skip-build) SKIP=skip;; --dest) DEST=$2; shift;; --arch) ARCH=$2; shift;; --stage) STAGE=$2; shift;; *) echo "unknown argument: $1"; exit 2;; esac; shift
done
cd "$ROOT"
. "$ROOT/adzim/installer/mac-common.sh"
mac_check_brain kraf_otak.py
mac_build_flags "$ROOT"
export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-2}
mac_build "$ARCH" "-p vectorcraft -p vectorcraft-cli" vectorcraft vectorcraft-cli $SKIP
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
SHA=$(git rev-parse HEAD)
NAME=VectorAI; BUNDLE_ID=my.adzim.vektorkraf
WORK=$ROOT/target/vektorkraf-app; APP="$WORK/$NAME.app"
rm -rf "$WORK"; mkdir -p "$APP"/Contents/{MacOS,Resources/adzim}

# the launcher (opens the control channel for Adzim) is the bundle's executable; it execs the engine
cp "$MAC_BIN"/vectorcraft "$APP/Contents/MacOS/vektorkraf-engine"
cp adzim/app-launcher.zsh "$APP/Contents/MacOS/$NAME"
chmod 755 "$APP/Contents/MacOS/$NAME"
cp "$MAC_BIN"/vectorcraft-cli "$APP/Contents/MacOS/vectorcraft-cli"
mac_copy_brain "$APP/Contents/Resources/adzim"   # shared by all the apps (adzim-agent, beside this repo)
cp adzim/VEKTORKRAF.md "$APP/Contents/Resources/adzim/"
# CFBundleIconFile is the name
cp adzim/brand/VectorAI.icns "$APP/Contents/Resources/$NAME.icns"
cp NOTICE LICENSE-MIT LICENSE-APACHE "$APP/Contents/Resources/"
BUILD_JSON="{\"version\": \"$VERSION\", \"commit\": \"$SHA\", \"branch\": \"$(git rev-parse --abbrev-ref HEAD)\", \"repo\": \"$(mac_repo_field "$ROOT" "$STAGE")\", \"built\": \"$(date -u +%Y-%m-%dT%H:%M:%SZ)\""
print -r -- "$BUILD_JSON}" > "$APP/Contents/Resources/adzim-build.json"
# the panel's build.json: the app's name, port and engine
print -r -- "$BUILD_JSON, \"app_name\": \"$NAME\", \"port\": 7994, \"engine\": \"vektorkraf-engine\"}" > "$APP/Contents/Resources/adzim/build.json"
python3 -c 'import json,sys; json.load(open(sys.argv[1]))' "$APP/Contents/Resources/adzim/build.json"
# What's New (the app bar's button): this branch's own commits, newest first, without the merges of upstream
# Not in an app for other Macs: this repo's history stays here (nor does Windows have it)
[[ -n $STAGE ]] || git log --first-parent --no-merges -40 --date=short --format='%ad%x09%s' | python3 -c '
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
mac_sign "$APP/Contents/MacOS/vectorcraft-cli"
mac_build_menubar "$APP/Contents/MacOS" "$ARCH"
mac_sign "$APP/Contents/MacOS/agent-menubar"
mac_sign --entitlements packaging/macos/entitlements.plist "$APP/Contents/MacOS/vektorkraf-engine"
mac_sign --entitlements packaging/macos/entitlements.plist "$APP"
codesign --verify --strict "$APP"
if [[ -n $STAGE ]]; then
  mkdir -p "$STAGE"; rm -rf "$STAGE/VectorAI.app"; ditto "$APP" "$STAGE/VectorAI.app"
  echo "Made $STAGE/VectorAI.app ($VERSION)"; exit 0
fi

[[ -d "$DEST/$NAME.app" ]] && rm -rf "$DEST/$NAME.app"
ditto "$APP" "$DEST/$NAME.app"
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$DEST/$NAME.app"
echo "Installed $DEST/$NAME.app ($VERSION, ${SHA:0:7})"
# the app was renamed from VektorKraf: the old one goes to the Trash (its settings and chats stay, in the same data folder)
if [[ -d "$DEST/VektorKraf.app" ]] && pgrep -f "$DEST/VektorKraf.app/" >/dev/null; then
  echo "The old $DEST/VektorKraf.app is still open: close it, then move it to the Trash"
elif [[ -d "$DEST/VektorKraf.app" ]]; then
  osascript -e "tell application \"Finder\" to delete POSIX file \"$DEST/VektorKraf.app\"" >/dev/null 2>&1 || mv "$DEST/VektorKraf.app" ~/.Trash/
  echo "Moved the old $DEST/VektorKraf.app (old name) to the Trash"
fi
