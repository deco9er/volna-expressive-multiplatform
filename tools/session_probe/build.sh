#!/usr/bin/env bash
set -euo pipefail
: "${ANDROID_JAR:?set path to android.jar}" "${ANDROID_BT:?set build-tools directory}" "${JAVA_HOME:?set JDK directory}"
test -n "${1:-}" && test ! -e "$1" || { echo 'Pass a NEW output directory'; exit 2; }
src="$(cd "$(dirname "$0")" && pwd)"
mkdir -p "$1"; out="$(cd "$1" && pwd)"
mkdir -p "$out/classes" "$out/dex"
"$JAVA_HOME/bin/javac" --release 11 -encoding UTF-8 -cp "$ANDROID_JAR" -d "$out/classes" "$src"/SessionProbe.java "$src"/../../android/java/io/github/spolzermod/yamusicrs/SessionStore.java
mapfile -t classes < <(find "$out/classes" -name '*.class')
"$ANDROID_BT/d8" --min-api 26 --lib "$ANDROID_JAR" --output "$out/dex" "${classes[@]}"
"$JAVA_HOME/bin/keytool" -genkeypair -keystore "$out/probe.jks" -storepass only-a-test-key -keypass only-a-test-key -alias probe -keyalg RSA -keysize 2048 -validity 10 -dname 'CN=Disposable Session Probe'
for version in 1 2; do
  cat > "$out/AndroidManifest.xml" <<MANIFEST
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="dev.volna.synthetic.sessionprobe" android:versionCode="$version" android:versionName="0.$version">
<uses-sdk android:minSdkVersion="26" android:targetSdkVersion="35"/>
<application android:allowBackup="false" android:label="Synthetic session probe"/>
<instrumentation android:name="volna.qa.SessionProbe" android:targetPackage="dev.volna.synthetic.sessionprobe"/>
</manifest>
MANIFEST
  "$ANDROID_BT/aapt2" link -I "$ANDROID_JAR" --manifest "$out/AndroidManifest.xml" -o "$out/base$version.apk"
  (cd "$out/dex" && "$JAVA_HOME/bin/jar" uf "$out/base$version.apk" classes.dex)
  "$ANDROID_BT/zipalign" -f 4 "$out/base$version.apk" "$out/aligned$version.apk"
  "$ANDROID_BT/apksigner" sign --ks "$out/probe.jks" --ks-pass pass:only-a-test-key --out "$out/probe$version.apk" "$out/aligned$version.apk"
  "$ANDROID_BT/apksigner" verify "$out/probe$version.apk"
done
