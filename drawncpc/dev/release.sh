#!/bin/sh
# Builds the DrawnCPC.app that goes into a GitHub release, signed, notarized and stapled, and the
# zip and disk image beside it: target/dist/DrawnCPC.app, DrawnCPC-<version digits>-mac.zip and
# DrawnCPC-<version digits>-mac.dmg.
#
#   sh dev/release.sh
#
# One file: the fonts and the About picture are built into the binary (unpacked into the app data
# folder on first start), so the bundle holds nothing but the executable and its icon.
#
# A Rust binary keeps the absolute paths of the sources it was built from (panic messages,
# generated code), which name the builder's home folder; they are remapped to /cargo and /build
# here, and the check near the end fails if a local path is left.
#
# Signing and notarizing THE APP need nothing stored on the machine: no Developer ID certificate in
# the keychain and no app-specific password. Both go through the Apple ID that Xcode is signed in to
# (Xcode > Settings > Accounts, a member of the team below). Xcode signs with a cloud-managed
# Developer ID certificate, uploads for notarization over the same account, and hands the notarized
# app back with its ticket stapled.
#
# THE DISK IMAGE cannot use that route: a .dmg is signed locally by `codesign`, which needs a real
# "Developer ID Application" identity (certificate AND private key) in the login keychain, and it is
# notarized by `notarytool`, which needs its own stored credentials. Both are listed under
# "what is missing" below if they are not there, and the script stops rather than leave an unsigned
# disk image behind.
# Signed out, or offline, the script still builds the bundle and says what it skipped, so it can be
# built and run locally; such a bundle is only for testing and must not be released.
set -eu

TEAM=F5H2D34D9G
BUNDLE_ID=com.appomobi.drawncpc
APP_NAME="DrawnCPC"
BIN=DrawnCPC
MIN_MACOS=11.0
# One notarytool profile serves every app on this Mac, so the default is the plain name "notary";
# `xcrun notarytool store-credentials` writes it. See the message below, and ~/MAC-SIGNING.md.
NOTARY_PROFILE=${DRAWNCPC_NOTARY_PROFILE:-notary}

app=$(cd "$(dirname "$0")/.." && pwd)
repo=$(cd "$app/.." && pwd)
dist="$app/target/dist"
bundle="$dist/$APP_NAME.app"
cargo_home=${CARGO_HOME:-$HOME/.cargo}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$app/Cargo.toml" | head -1)
# The release files are named with the version's digits only: 1.0.1 -> 101, as DrawnCPC-101-mac.dmg
# beside the Windows DrawnCPC-101-win64.exe.
digits=$(echo "$version" | tr -d '.')

echo "$APP_NAME $version"

# ---------------------------------------------------------------- the binary
# Both architectures, so the download runs on Apple silicon and on Intel.
RUSTFLAGS="--remap-path-prefix=$cargo_home=/cargo --remap-path-prefix=$repo=/build"
export RUSTFLAGS
CARGO_TARGET_DIR="$dist"
export CARGO_TARGET_DIR
cd "$app"
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    echo "building $target"
    cargo build --release --target "$target"
done

# ---------------------------------------------------------------- the bundle
rm -rf "$bundle"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
lipo -create -output "$bundle/Contents/MacOS/$BIN" \
    "$dist/aarch64-apple-darwin/release/$BIN" \
    "$dist/x86_64-apple-darwin/release/$BIN"
# Nothing but the binary goes in MacOS/: Apple's notary service reads everything there as code and
# rejects the signature over a font or a licence sitting next to the executable ("The signature of
# the binary is invalid"). The fonts and the About picture are built into the binary, so the bundle
# needs no assets folder at all. The build script also drops icon.ico next to the exe for the Dock
# icon of a bare executable; a bundle takes its icon from Info.plist instead, so it is not copied.

# The icon: the same icon.ico the Windows build uses, as an .icns.
iconset=$(mktemp -d)/AppIcon.iconset
mkdir -p "$iconset"
sips -s format png "$app/icon.ico" --out "$iconset/base.png" > /dev/null
for size in 16 32 128 256 512; do
    sips -z $size $size "$iconset/base.png" --out "$iconset/icon_${size}x${size}.png" > /dev/null
    double=$((size * 2))
    sips -z $double $double "$iconset/base.png" --out "$iconset/icon_${size}x${size}@2x.png" > /dev/null
done
rm "$iconset/base.png"
iconutil -c icns "$iconset" -o "$bundle/Contents/Resources/AppIcon.icns"
rm -rf "$(dirname "$iconset")"

cat > "$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>$APP_NAME</string>
    <key>CFBundleDisplayName</key><string>$APP_NAME</string>
    <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
    <key>CFBundleExecutable</key><string>$BIN</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$MIN_MACOS</string>
    <key>NSHighResolutionCapable</key><true/>
    <!-- A normal app with a Dock icon and a window, not a menu-bar-only one. -->
    <key>LSUIElement</key><false/>
</dict>
</plist>
PLIST

# No path of this machine inside the binary.
for path in "$HOME" "$repo" "$(id -un)"; do
    if strings -a "$bundle/Contents/MacOS/$BIN" | grep -qF "$path"; then
        echo "local paths still in the binary: $path" >&2
        exit 1
    fi
done

# ---------------------------------------------------------------- signature
# Ad-hoc, with the hardened runtime turned on: Xcode's distribution step reads the runtime flag off
# the binary it is given and refuses an input without it ("Hardened Runtime is Not Enabled"). It
# replaces this signature with the real one.
codesign --force --options runtime --sign - "$bundle"

# ---------------------------------------------------------------- notarize the app
# A hand-made archive is all `xcodebuild -exportArchive` needs to sign and submit.
archive="$dist/$APP_NAME.xcarchive"
rm -rf "$archive" "$dist/notarized"
mkdir -p "$archive/Products/Applications"
cp -R "$bundle" "$archive/Products/Applications/"
cat > "$archive/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>ArchiveVersion</key><integer>2</integer>
    <key>Name</key><string>$APP_NAME</string>
    <key>SchemeName</key><string>$APP_NAME</string>
    <key>CreationDate</key><date>$(date -u +%Y-%m-%dT%H:%M:%SZ)</date>
    <key>ApplicationProperties</key><dict>
        <key>ApplicationPath</key><string>Applications/$APP_NAME.app</string>
        <key>CFBundleIdentifier</key><string>$BUNDLE_ID</string>
        <key>CFBundleShortVersionString</key><string>$version</string>
        <key>CFBundleVersion</key><string>$version</string>
    </dict>
</dict>
</plist>
PLIST
cat > "$dist/exportOptions.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>method</key><string>developer-id</string>
    <key>teamID</key><string>$TEAM</string>
    <key>signingStyle</key><string>automatic</string>
    <key>destination</key><string>upload</string>
</dict>
</plist>
PLIST

release="$bundle"
signed=no
echo "signing and submitting for notarization"
if xcodebuild -exportArchive -archivePath "$archive" -exportOptionsPlist "$dist/exportOptions.plist" \
        -exportPath "$dist/uploaded" -allowProvisioningUpdates > "$dist/upload.log" 2>&1; then
    # Notarization takes a minute or two; the notarized app comes back with its ticket stapled.
    echo "waiting for notarization"
    for _ in $(seq 1 30); do
        sleep 20
        rm -rf "$dist/notarized"
        if xcodebuild -exportNotarizedApp -archivePath "$archive" -exportPath "$dist/notarized" > "$dist/notarize.log" 2>&1; then
            release="$dist/notarized/$APP_NAME.app"
            signed=yes
            break
        fi
        # "Invalid" is Apple's verdict, not a wait: stop and show why.
        if grep -q 'error: Invalid' "$dist/notarize.log"; then
            echo "notarization was refused; Apple's reasons:" >&2
            for log in "$archive"/Submissions/*/notarization-log.json; do
                [ -f "$log" ] && /usr/bin/python3 -c 'import json,sys
d = json.load(open(sys.argv[1]))
print(" ", d.get("status"), "-", d.get("statusSummary"))
for i in d.get("issues") or []:
    print("  -", i.get("severity"), i.get("path", ""), i.get("message"))' "$log" >&2
            done
            exit 1
        fi
    done
    if [ "$signed" = no ]; then
        echo "WARNING: notarization did not finish in time; see $dist/notarize.log." >&2
        echo "         Run the script again: the submission keeps going on Apple's side." >&2
        exit 1
    fi
    xcrun stapler validate "$release" > /dev/null
    spctl --assess --type execute "$release" > /dev/null
    echo "notarized, stapled, and Gatekeeper accepts it"
else
    echo "WARNING: could not sign through the Apple account; see $dist/upload.log."
    echo "         The bundle below is ad-hoc signed for local use only and must not be released."
fi

# ---------------------------------------------------------------- the disk image
# Only ever made from a notarized app, and only when it can be signed: an unsigned .dmg warns on
# every machine that downloads it, which is what this release is meant to fix.
dmg="$dist/$APP_NAME-$digits-mac.dmg"
rm -f "$dmg"

if [ "$signed" = no ]; then
    echo
    echo "no disk image: the app is not notarized (see the warning above)."
    exit 1
fi

# ---------------------------------------------------------------- the zip
# The bundle on its own, for anyone who would rather not mount a disk image, and the fallback when
# no "Developer ID Application" identity exists to sign the .dmg with. It needs no signature of its
# own: the notarization ticket is stapled to the app inside, so Gatekeeper is clean on unzip.
# `ditto` keeps the bundle's symlinks and metadata, which a plain `zip` does not.
zip="$dist/$APP_NAME-$digits-mac.zip"
rm -f "$zip"
ditto -c -k --keepParent "$release" "$zip"
echo "the zip is made from the notarized app"

# A "Developer ID Application" identity is a certificate AND its private key in the login keychain.
# Xcode's cloud signing does not leave one behind, so it has to be created once, by hand.
devid=$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: .*\)"/\1/p' | head -1)
if [ -z "$devid" ]; then
    cat >&2 <<'MISSING'

what is missing: a Developer ID Application certificate
  The app above is signed by Apple's cloud signing, which leaves no key on this Mac, so `codesign`
  has nothing to sign the disk image with. One person with the Account Holder role creates it once:
    Xcode > Settings > Accounts > (the team's Apple ID) > Manage Certificates... > + >
    Developer ID Application
  That writes the certificate and its private key into the login keychain; after it,
  `security find-identity -v -p codesigning` lists "Developer ID Application: ... (TEAM)".
  Note Apple allows only a few Developer ID certificates per account, and revoking one breaks
  everything already signed with it, so reuse an existing key (export it from the Mac that has it as
  a .p12 and import it here) if the team already has one.
MISSING
    exit 1
fi

# notarytool keeps its own credentials; Xcode's account is not shared with it.
if ! xcrun notarytool history --keychain-profile "$NOTARY_PROFILE" > /dev/null 2>&1; then
    cat >&2 <<MISSING

what is missing: notarytool credentials for the disk image
  Stored once, under the profile name this script expects:
    xcrun notarytool store-credentials "$NOTARY_PROFILE" \\
        --apple-id <the team's Apple ID> --team-id $TEAM --password <app-specific password>
  The app-specific password is made at appleid.apple.com > Sign-In and Security > App-Specific
  Passwords (an ordinary account password is refused). An App Store Connect API key works too:
    xcrun notarytool store-credentials "$NOTARY_PROFILE" \\
        --key <AuthKey_XXXX.p8> --key-id <KEY_ID> --issuer <ISSUER_UUID>
MISSING
    exit 1
fi

echo "building the disk image"
stage=$(mktemp -d)
cp -R "$release" "$stage/$APP_NAME.app"
ln -s /Applications "$stage/Applications"
hdiutil create -volname "$APP_NAME" -srcfolder "$stage" -ov -format UDZO "$dmg" > /dev/null
rm -rf "$stage"

echo "signing the disk image"
codesign --force --timestamp --sign "$devid" "$dmg"

echo "notarizing the disk image"
xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" --wait
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg" > /dev/null
# How Gatekeeper judges a downloaded disk image.
spctl -a -t open --context context:primary-signature "$dmg"
echo "the disk image is signed, notarized and stapled"

echo
echo "$release"
echo "$zip"
echo "SHA256 $(shasum -a 256 "$zip" | cut -d' ' -f1)"
echo "$dmg"
echo "SHA256 $(shasum -a 256 "$dmg" | cut -d' ' -f1)"
