#!/usr/bin/env bash
set -euo pipefail

# Package RSyncor as a macOS .app bundle, plus zip and dmg archives.
# Usage:
#   ./scripts/package.sh              # release build
#   ./scripts/package.sh --debug      # debug build
#   ./scripts/package.sh --no-build   # reuse existing binary (with --debug/--release)

cd "$(dirname "$0")/.."

APP_NAME="RSyncor"
BUNDLE_ID="com.rsyncor.app"
PROFILE="release"
BUILD=1

while [[ $# -gt 0 ]]; do
    case "$1" in
        --debug) PROFILE="debug" ;;
        --release) PROFILE="release" ;;
        --no-build) BUILD=0 ;;
        -h|--help)
            echo "Usage: $0 [--debug|--release] [--no-build]"
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            echo "Usage: $0 [--debug|--release] [--no-build]" >&2
            exit 2
            ;;
    esac
    shift
done

if [[ ! -f Cargo.toml ]]; then
    echo "error: Cargo.toml not found; run this script from the project" >&2
    exit 1
fi

VERSION="$(awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' Cargo.toml)"
if [[ -z "${VERSION}" ]]; then
    echo "error: could not read package version from Cargo.toml" >&2
    exit 1
fi

OS="$(uname -s)"
ARCH="$(uname -m)"
case "${ARCH}" in
    arm64|aarch64) ARCH="arm64" ;;
    x86_64|amd64) ARCH="x86_64" ;;
esac

if [[ "${BUILD}" -eq 1 ]]; then
    if [[ "${PROFILE}" == "release" ]]; then
        cargo build --release
    else
        cargo build
    fi
fi

BIN="target/${PROFILE}/${APP_NAME}"
if [[ ! -x "${BIN}" ]]; then
    echo "error: binary not found: ${BIN} (build first or omit --no-build)" >&2
    exit 1
fi

DIST_DIR="dist"
mkdir -p "${DIST_DIR}"

if [[ "${OS}" == "Linux" ]]; then
    TAR="${DIST_DIR}/${APP_NAME}-${VERSION}-linux-${ARCH}.tar.gz"
    rm -f "${TAR}"
    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/rsyncor-linux.XXXXXX")"
    trap 'rm -rf "${STAGE}"' EXIT
    cp "${BIN}" "${STAGE}/${APP_NAME}"
    chmod +x "${STAGE}/${APP_NAME}"
    tar -czf "${TAR}" -C "${STAGE}" "${APP_NAME}"
    rm -rf "${STAGE}"
    trap - EXIT
    echo "Built:"
    echo "  ${TAR}"
    exit 0
fi

if [[ "${OS}" != "Darwin" ]]; then
    echo "error: unsupported platform: ${OS}" >&2
    exit 1
fi

APP="${DIST_DIR}/${APP_NAME}.app"
ZIP="${DIST_DIR}/${APP_NAME}-${VERSION}-macos-${ARCH}.zip"
DMG="${DIST_DIR}/${APP_NAME}-${VERSION}-macos-${ARCH}.dmg"

rm -rf "${APP}"
mkdir -p "${APP}/Contents/MacOS" "${APP}/Contents/Resources"

cp "${BIN}" "${APP}/Contents/MacOS/${APP_NAME}"
chmod +x "${APP}/Contents/MacOS/${APP_NAME}"
if [[ -f icons/AppIcon.icns ]]; then
    cp icons/AppIcon.icns "${APP}/Contents/Resources/AppIcon.icns"
fi

cat > "${APP}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>${APP_NAME}</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIconName</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleDisplayName</key>
    <string>${APP_NAME}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key>
    <string>12.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.utilities</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

printf 'APPL????' > "${APP}/Contents/PkgInfo"

if command -v codesign >/dev/null 2>&1; then
    if ! codesign --force --deep --sign - "${APP}" >/dev/null 2>&1; then
        echo "error: codesign failed" >&2
        exit 1
    fi
    codesign --verify --deep --strict "${APP}"
fi

mkdir -p "${DIST_DIR}"
rm -f "${ZIP}" "${DMG}"
if command -v xattr >/dev/null 2>&1; then
    xattr -cr "${APP}" 2>/dev/null || true
fi
COPYFILE_DISABLE=1 ditto -c -k --norsrc --noextattr --noqtn --noacl --keepParent "${APP}" "${ZIP}"

if command -v diskutil >/dev/null 2>&1 && diskutil image create from --help >/dev/null 2>&1; then
    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/rsyncor-dmg.XXXXXX")"
    trap 'rm -rf "${STAGE}"' EXIT
    cp -R "${APP}" "${STAGE}/"
    ln -s /Applications "${STAGE}/Applications"
    DMG_LOG="$(mktemp "${TMPDIR:-/tmp}/rsyncor-dmg-log.XXXXXX")"
    if diskutil image create from --format UDZO --volumeName "${APP_NAME}" "${STAGE}" "${DMG}" >"${DMG_LOG}" 2>&1; then
        rm -f "${DMG_LOG}"
        rm -rf "${STAGE}"
        trap - EXIT
    else
        cat "${DMG_LOG}" >&2
        rm -f "${DMG_LOG}" "${DMG}"
        rm -rf "${STAGE}"
        trap - EXIT
    fi
fi
if [[ ! -f "${DMG}" ]] && command -v hdiutil >/dev/null 2>&1; then
    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/rsyncor-dmg.XXXXXX")"
    trap 'rm -rf "${STAGE}"' EXIT
    cp -R "${APP}" "${STAGE}/"
    ln -s /Applications "${STAGE}/Applications"
    hdiutil create -volname "${APP_NAME}" -srcfolder "${STAGE}" -ov -format UDZO "${DMG}" >/dev/null
    rm -rf "${STAGE}"
    trap - EXIT
fi
if [[ ! -f "${DMG}" ]]; then
    echo "error: could not create dmg (need diskutil or hdiutil)" >&2
    exit 1
fi

echo "Built:"
echo "  ${APP}"
[[ -f "${ZIP}" ]] && echo "  ${ZIP}"
[[ -f "${DMG}" ]] && echo "  ${DMG}"
