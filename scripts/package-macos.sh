#!/usr/bin/env bash
# Builds Strata.app and a DMG from this checkout, with every non-system library inside.
#   ./scripts/package-macos.sh [OUTPUT_DIR]        (default: target/macos)
# Environment:
#   STRATA_SIGN_IDENTITY  codesign identity; "-" (default) signs ad hoc, for local use only.
#                         A "Developer ID Application" identity also turns on the hardened
#                         runtime and a secure timestamp, as notarization requires.
#   STRATA_NOTARY_PROFILE notarytool keychain profile; when set, the DMG is notarized and
#                         stapled (needs a Developer ID identity).
#   STRATA_BUILD_KIND, STRATA_RELEASE_TAG, STRATA_BUILD_COMMIT  as for the Linux packages.
# The app runs on the newest macOS any bundled library was built for, so build releases on
# the oldest macOS they should support.
set -euo pipefail
[[ "$(uname -s)" == Darwin ]] || { echo "package-macos.sh runs only on macOS" >&2; exit 2; }
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="${1:-$root/target/macos}"
identity="${STRATA_SIGN_IDENTITY:--}"
cd "$root"

version="$(sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
[[ -n "$version" ]] || { echo "package-macos.sh: no version in Cargo.toml" >&2; exit 1; }

echo "==> Building strata $version"
# The updater replaces Linux installs; the app is updated by a new DMG.
STRATA_UPDATER=disabled cargo build --release --locked --bin strata

app="$out/Strata.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources"
cp target/release/strata "$app/Contents/MacOS/strata"
cp -R data/plugins "$app/Contents/Resources/plugins"
cp LICENSE THIRD_PARTY_LICENSES.md "$app/Contents/Resources/"

echo "==> Bundling libraries"
# is_bundled LIB: whether LIB comes from outside the system and so must travel with the app.
is_bundled() {
  case "$1" in
    /System/* | /usr/lib/*) return 1 ;;
    *) return 0 ;;
  esac
}
# resolve REF LOADER: the file a load command REF names, as seen from the library LOADER.
resolve() {
  local ref=$1 loader=$2 dir rpath
  dir="$(dirname "$loader")"
  case "$ref" in
    @loader_path/*) echo "$dir/${ref#@loader_path/}" ;;
    @rpath/*)
      while read -r rpath; do
        rpath="${rpath/@loader_path/$dir}"
        if [[ -e "$rpath/${ref#@rpath/}" ]]; then echo "$rpath/${ref#@rpath/}"; return; fi
      done < <(otool -l "$loader" | awk '/LC_RPATH/{getline; getline; print $2}')
      echo "$dir/${ref#@rpath/}" ;;
    *) echo "$ref" ;;
  esac
}
# dependencies FILE ORIGIN: the libraries FILE loads, one "reference<TAB>path" a line, with
# relative references resolved from ORIGIN, where FILE was copied from.
dependencies() {
  local file=$1 origin=$2 ref
  otool -L "$file" | tail -n +2 | awk '{print $1}' | while read -r ref; do
    [[ "$(basename "$ref")" == "$(basename "$file")" ]] && continue
    printf '%s\t%s\n' "$ref" "$(resolve "$ref" "$origin")"
  done
}
frameworks="$app/Contents/Frameworks"
# Each entry is "copy<TAB>origin".
queue=("$app/Contents/MacOS/strata"$'\t'"$root/target/release/strata")
while ((${#queue[@]})); do
  IFS=$'\t' read -r file origin <<<"${queue[0]}"
  queue=("${queue[@]:1}")
  while IFS=$'\t' read -r ref path; do
    is_bundled "$path" || continue
    name="$(basename "$path")"
    if [[ ! -e "$frameworks/$name" ]]; then
      [[ -e "$path" ]] || { echo "package-macos.sh: $file needs missing $path" >&2; exit 1; }
      cp -L "$path" "$frameworks/$name"
      chmod 0644 "$frameworks/$name"
      install_name_tool -id "@rpath/$name" "$frameworks/$name" 2>/dev/null
      queue+=("$frameworks/$name"$'\t'"$(realpath "$path")")
    fi
    install_name_tool -change "$ref" "@rpath/$name" "$file" 2>/dev/null
  done < <(dependencies "$file" "$origin")
done
install_name_tool -add_rpath "@executable_path/../Frameworks" "$app/Contents/MacOS/strata"
for lib in "$frameworks"/*.dylib; do
  install_name_tool -add_rpath "@loader_path" "$lib" 2>/dev/null || true
done
if otool -L "$app/Contents/MacOS/strata" "$frameworks"/*.dylib | grep -Eq '^\s+/(opt|usr/local)/'; then
  echo "package-macos.sh: a library still points outside the app:" >&2
  otool -L "$app/Contents/MacOS/strata" "$frameworks"/*.dylib | grep -E '^\s+/(opt|usr/local)/' >&2
  exit 1
fi

# The newest minimum any bundled binary declares is the app's.
minimum="$(for file in "$app/Contents/MacOS/strata" "$frameworks"/*.dylib; do
  otool -l "$file" | awk '/LC_BUILD_VERSION/{found=1} found && $1=="minos"{print $2; exit}'
done | sort -t. -k1,1n -k2,2n | tail -1)"
echo "==> Runs on macOS $minimum or later"

sed -e "s/@VERSION@/$version/g" -e "s/@MINIMUM_SYSTEM@/$minimum/g" \
  packaging/macos/Info.plist.in > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null

echo "==> Translating the privacy prompts"
# Strata's locales, as the .lproj folder macOS looks for each in.
for pair in en:en pl:pl fr:fr hu:hu de:de es:es ja:ja pt-BR:pt-BR ko:ko vi:vi it:it tr:tr \
  ru:ru sv:sv zh-CN:zh-Hans zh-TW:zh-Hant; do
  locale="${pair%%:*}"
  folder="$app/Contents/Resources/${pair#*:}.lproj"
  mkdir -p "$folder"
  plutil -extract "$locale" xml1 -o "$folder/InfoPlist.strings" packaging/macos/InfoPlist.json
done

echo "==> Drawing the icon"
iconset="$(mktemp -d)/Strata.iconset"
mkdir -p "$iconset"
swift packaging/macos/icon.swift data/icons/scalable/apps/io.github.lgse.Strata.svg "$iconset/full.png" 1024
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$iconset/full.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" "$iconset/full.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
rm "$iconset/full.png"
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Strata.icns"

echo "==> Signing with ${identity}"
sign=(codesign --force --sign "$identity")
[[ "$identity" == "-" ]] || sign+=(--options runtime --timestamp)
for lib in "$frameworks"/*.dylib; do
  "${sign[@]}" "$lib"
done
"${sign[@]}" "$app"
codesign --verify --strict --deep "$app"

echo "==> Checking that the app starts on its own libraries"
env -i HOME="$HOME" PATH=/usr/bin:/bin "$app/Contents/MacOS/strata" --version

dmg="$out/Strata-$version.dmg"
echo "==> Making $dmg"
stage="$(mktemp -d)"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
rm -f "$dmg"
hdiutil create -quiet -volname "Strata" -srcfolder "$stage" -format UDZO -fs HFS+ "$dmg"
rm -rf "$stage"
[[ "$identity" == "-" ]] || codesign --force --sign "$identity" --timestamp "$dmg"

if [[ -n "${STRATA_NOTARY_PROFILE:-}" ]]; then
  [[ "$identity" != "-" ]] || { echo "package-macos.sh: notarizing needs STRATA_SIGN_IDENTITY" >&2; exit 1; }
  echo "==> Notarizing"
  xcrun notarytool submit "$dmg" --keychain-profile "$STRATA_NOTARY_PROFILE" --wait
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
fi
echo "==> Done: $app and $dmg"
