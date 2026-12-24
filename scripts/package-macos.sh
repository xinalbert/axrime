#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
sh scripts/build-macos.sh

app=target/AxRime.app
plist="$app/Contents/Info.plist"
version=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")
build=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$plist")
minimum_os=$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' "$plist")
arch=$(lipo -archs "$app/Contents/MacOS/AxRime")
identifier=im.axrime.inputmethod.AxRime.pkg

stage=$(mktemp -d target/axrime-pkg.XXXXXX)
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/payload"
ditto "$app" "$stage/payload/AxRime.app"
pkgbuild --analyze --root "$stage/payload" "$stage/components.plist"
plutil -replace 0.BundleIsRelocatable -bool NO "$stage/components.plist"
pkgbuild --root "$stage/payload" --component-plist "$stage/components.plist" \
    --install-location '/Library/Input Methods' --identifier "$identifier" \
    --version "$version.$build" --scripts scripts/macos-package "$stage/AxRimeInputMethod.pkg"

cat > "$stage/Distribution.xml" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<installer-gui-script minSpecVersion="2">
    <title>AxRime $version</title>
    <welcome file="Welcome.html" mime-type="text/html"/>
    <options customize="never" require-scripts="false" hostArchitectures="$arch"/>
    <domains enable_anywhere="false" enable_currentUserHome="false" enable_localSystem="true"/>
    <volume-check>
        <allowed-os-versions>
            <os-version min="$minimum_os"/>
        </allowed-os-versions>
    </volume-check>
    <choices-outline>
        <line choice="default"><line choice="$identifier"/></line>
    </choices-outline>
    <choice id="default"/>
    <choice id="$identifier" visible="false">
        <pkg-ref id="$identifier"/>
    </choice>
    <pkg-ref id="$identifier" version="$version.$build">#AxRimeInputMethod.pkg</pkg-ref>
</installer-gui-script>
EOF

package="AxRime-$version-test-$build-macos-$arch.pkg"
if [ -n "${AXRIME_BUNDLED_DICTIONARIES:-}" ]; then
    package="AxRime-$version-test-$build-macos-$arch-bilingual.pkg"
    if [ -f "$AXRIME_BUNDLED_DICTIONARIES/german.dict.yaml" ]; then
        package="AxRime-$version-test-$build-macos-$arch-multilingual.pkg"
    fi
fi
productbuild --distribution "$stage/Distribution.xml" --package-path "$stage" \
    --resources scripts/macos-package-resources "$stage/$package"
mv "$stage/$package" "target/$package"
printf '%s\n' "$PWD/target/$package"
