# ytm-rs for Android

The native Android port compiles `ytm-rs` (`src/lib.rs`) into `libytm_rs.so` via `cargo-ndk`, and packages it inside a thin `NativeActivity` Gradle host under `android/`.

## Requirements

- JDK 17 (`JAVA_HOME`)
- Android SDK platform 36, build-tools 36.0.0, and Android NDK (`ANDROID_HOME`)
- Rust toolchain with `aarch64-linux-android` (`x86_64-linux-android` too for debug emulator builds)
- `cargo-ndk` (`cargo install cargo-ndk`)
- `libclang` (`LIBCLANG_PATH`) for `rquickjs` bindgen on Android

## Building inside `e:\Desktop\Music` on Windows

All Cargo, Rustup, Gradle, and temp paths stay inside `e:\Desktop\Music` via `..\env.ps1`:

```powershell
. .\..\env.ps1
.\android\build.ps1 debug -Abis arm64-v8a
# or release:
.\android\build.ps1 release
```

Outputs:
- `android/app/build/outputs/apk/debug/app-debug.apk` (`io.github.grapedjuice.ytmrs.debug`)
- `android/app/build/outputs/apk/release/app-release.apk` (`io.github.grapedjuice.ytmrs`)

## Building with GitHub Actions

Push this repo to GitHub to run `.github/workflows/android.yml` on `ubuntu-24.04` and download the built `.apk` from Actions artifacts.
