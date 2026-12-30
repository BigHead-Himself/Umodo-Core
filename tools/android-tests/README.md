# Tests on Android, as an app

`adb shell` may do other things than an app: it sees more folders and may run any program. This small app without a window
runs the test programs of this workspace with the rights that an app of Umodo has, so that a test says what an app can do.

```sh
export ANDROID_HOME=… ANDROID_NDK_HOME=… JAVA_HOME=…
python run.py -s <serial> seekore:live umodex:files                    # tests, in the app's own folder and in the shared storage
python run.py -s <serial> --env "SEED=7" --at shared seekore:live      # with settings for the tests, only in the shared storage
python run.py -s <serial> --args "watch /sdcard/Download 30" --at own seekore:ex-seek    # an example, with what it is given
```

- The programs are packed as libraries (`lib/<abi>/lib<name>.so`): Android only lets an app run programs that came with it.
- `run.py` gives the app the permission "All files access" (`appops`), and removes the app at the end (`--keep`: not).
- Without Gradle: `aapt2`, `javac`, `d8`, `zipalign` and `apksigner` from the Android tools are enough for one Java file.

Results of 2026-12-26, on Android 12 (a 32-bit phone) and Android 17 (the 64-bit emulator): all tests of `seekore` (`live`,
`seeker`, `lib`), `umodex` and `umodo-formats` pass in the app's own folder and in the shared storage. The app also hears within
0.2 seconds of files that another program writes to the shared storage.
