#!/usr/bin/env bash
# Verify a packaged archive, not loose build artifacts. No device or network is accessed.
set -euo pipefail
APK=${1:?Usage: verify-expressive-apk.sh file.apk}
: "${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK}"
BT=${ANDROID_BUILD_TOOLS:-$(find "$ANDROID_HOME/build-tools" -mindepth 1 -maxdepth 1 -type d | sort -V | tail -1)}
NDK=${ANDROID_NDK_ROOT:-$ANDROID_HOME/ndk/30.0.16248370}
RE="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-readelf"
WORK=$(mktemp -d)
trap 'rm -rf -- "$WORK"' EXIT
unzip -tq "$APK"
"$BT/zipalign" -P 16 -c 4 "$APK"
if [ "${APK_VERIFY_UNSIGNED:-0}" = "1" ]; then
    # Deliberately unsigned artifact for a user's own local signing.
    # This never claims installability and never accepts a wrong valid signature.
    if "$BT/apksigner" verify "$APK" > "$WORK/unsigned-check.txt" 2>&1; then
        echo 'Expected an unsigned artifact, found valid signature' >&2
        exit 1
    fi
    echo 'UNSIGNED: signature validity/installability not verified (local signing required).'
else
    "$BT/apksigner" verify --verbose --print-certs "$APK" | tee "$WORK/signature.txt"
    if [ -n "${APK_EXPECTED_CERT_SHA256:-}" ]; then
        grep -F "Signer #1 certificate SHA-256 digest: $APK_EXPECTED_CERT_SHA256" "$WORK/signature.txt"
    fi
    # Normal verification for minSdk=26 chooses v2. Explicitly check the optional v1 record too.
    "$BT/apksigner" verify --min-sdk-version 21 --verbose "$APK" | grep -F 'Verified using v1 scheme (JAR signing): true'
fi
"$BT/aapt" dump badging "$APK" > "$WORK/badging.txt"
for requirement in "package: name='io.github.spolzermod.yamusicrs.expressive.release'" "sdkVersion:'26'" "targetSdkVersion:'35'" "launchable-activity: name='android.app.NativeActivity'" "native-code: 'arm64-v8a'" "application-label:'Volna Expressive'"; do grep -F "$requirement" "$WORK/badging.txt"; done
# No debug/backup install; stable existing Volna Expressive package and newer version.
"$BT/aapt" dump xmltree "$APK" AndroidManifest.xml > "$WORK/manifest.txt"
"$BT/aapt" dump xmltree "$APK" res/xml/account_data_extraction.xml > "$WORK/backup.txt"
grep -E 'versionCode.*0x27f0' "$WORK/manifest.txt"
grep -F 'versionName(0x0101021c)="1.2.24-expressive.24"' "$WORK/manifest.txt"
grep -E 'allowBackup.*0x0' "$WORK/manifest.txt"
grep -E 'fullBackupContent.*0x0' "$WORK/manifest.txt"
grep 'dataExtractionRules' "$WORK/manifest.txt"
grep -E 'enableOnBackInvokedCallback.*0xffffffff' "$WORK/manifest.txt"
# V11 asks only the ordinary per-app unknown-source permission. The actual
# installer still requires Android confirmation and explicit system resolution.
grep -F 'android.permission.REQUEST_INSTALL_PACKAGES' "$WORK/manifest.txt"
if grep -E 'android.permission.(QUERY_ALL_PACKAGES|INSTALL_PACKAGES)"' "$WORK/manifest.txt"; then
    echo 'Unexpected broad or privileged package permission' >&2; exit 1
fi
python3 - "$WORK/manifest.txt" <<'PYVERIFY'
import sys
s=open(sys.argv[1]).read().splitlines()
start=next(i for i,line in enumerate(s) if 'E: provider ' in line)
block='\n'.join(s[start:start+9])
assert 'io.github.spolzermod.yamusicrs.UpdateApkProvider' in block
assert 'io.github.spolzermod.yamusicrs.expressive.release.updates' in block
assert any('exported' in line and '0x0' in line for line in block.splitlines())
assert any('grantUriPermissions' in line and '0xffffffff' in line for line in block.splitlines())
assert any('android.intent.action.INSTALL_PACKAGE' in line for line in s)
assert any('android.settings.MANAGE_UNKNOWN_APP_SOURCES' in line for line in s)
print("V11 update provider: private, read URI grant, exact authority and narrow system queries")
PYVERIFY
grep 'cloud-backup' "$WORK/backup.txt"
grep 'device-transfer' "$WORK/backup.txt"
if grep -E 'debuggable.*0xffffffff' "$WORK/manifest.txt"; then echo 'APK unexpectedly debuggable' >&2; exit 1; fi
unzip -p "$APK" classes.dex > "$WORK/classes.dex"
"$BT/dexdump" "$WORK/classes.dex" > "$WORK/classes.txt"
for cls in MediaService SystemBars SessionStore SessionStore\$Helper ThemeIds UpdateInstaller UpdateApkProvider UpdateRules; do grep -F "Lio/github/spolzermod/yamusicrs/$cls;" "$WORK/classes.txt" | sed -n '1p'; done
grep -F 'keepScreenOn' "$WORK/classes.txt" | sed -n '1p'
grep -F 'backgroundTask' "$WORK/classes.txt" | sed -n '1p'
for method in loadOAuthConfig saveOAuthConfig clearOAuthConfig loadBoundSessionWithExpiry saveSessionBound; do
    grep -F "'$method'" "$WORK/classes.txt" | sed -n '1p'
done
if grep -E "name[[:space:]]*:[[:space:]]*'(loadPkceConfig|savePkceConfig|clearPkceConfig|loadSessionWithExpiry|saveSession)'" "$WORK/classes.txt"; then
    echo 'Retired config or unbound session method unexpectedly compiled' >&2; exit 1
fi
grep -F 'getParticleBackground' "$WORK/classes.txt" | sed -n '1p'
grep -F 'setParticleBackground' "$WORK/classes.txt" | sed -n '1p'

unzip -p "$APK" lib/arm64-v8a/libyamusic.so > "$WORK/app.so"
unzip -p "$APK" lib/arm64-v8a/libc++_shared.so > "$WORK/cxx.so"
"$RE" -h "$WORK/app.so" | grep -E 'Machine:.*AArch64'
"$RE" --dyn-syms "$WORK/app.so" > "$WORK/symbols"
for symbol in ANativeActivity_onCreate android_main; do grep -E "GLOBAL.*[[:space:]]$symbol$" "$WORK/symbols"; done
# For both ELF files ensure every loadable segment permits Android 16 KiB pages.
python3 - "$RE" "$WORK/app.so" "$WORK/cxx.so" <<'PY'
import os,subprocess,sys
for f in sys.argv[2:]:
    spec=subprocess.check_output([sys.argv[1],"-lW",f],text=True)
    aligns=[int(s.split()[-1],16) for s in spec.splitlines() if s.lstrip().startswith("LOAD ")]
    assert aligns and min(aligns)>=0x4000,(f,aligns)
    print(os.path.basename(f),"minimum ELF LOAD alignment:",min(aligns))
PY
unzip -p "$APK" res/raw/lucide_license.txt | grep -F 'Permission to use, copy, modify'
sha256sum "$APK"
