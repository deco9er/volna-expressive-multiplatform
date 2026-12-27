# Optional Android session update probe (synthetic data only)
Test code is outside android/java and is **never packaged into Volna**. It compiles
the real SessionStore.java into a separate test-only package
`dev.volna.synthetic.sessionprobe`, with no Internet permission or access to Volna's data.
The test APKs need no user login. The Android SDK, JDK 11+ and a test phone/emulator
(API 26+) are required. The host SQL regression suite does not replace these steps.

Set ANDROID_JAR, ANDROID_BT (build-tools directory) and JAVA_HOME and run
`bash build.sh /tmp/volna-probe` from this directory. The output must be a **new**
directory. Its disposable signing key is not a Volna signing key.

On an isolated test device with no earlier copy of the test package:
```sh
adb install /tmp/volna-probe/probe1.apk
adb shell am instrument -w -e phase init dev.volna.synthetic.sessionprobe/volna.qa.SessionProbe
adb install -r /tmp/volna-probe/probe2.apk
adb shell am instrument -w -e phase upgrade dev.volna.synthetic.sessionprobe/volna.qa.SessionProbe
adb shell am force-stop dev.volna.synthetic.sessionprobe
adb shell am instrument -w -e phase restart dev.volna.synthetic.sessionprobe/volna.qa.SessionProbe
```
Expect PASS init / upgrade / restart. This exercises Android Keystore, SQLite,
fresh IVs, expiry, tamper rejection, logout, force-stop and an actual APK update
using one package ID and signing key. It deliberately does not test real OAuth.
