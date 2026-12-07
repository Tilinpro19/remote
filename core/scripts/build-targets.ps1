# Pipeline de compilación multiplataforma para remote-core / remote-ffi (UniFFI)
param(
    [ValidateSet("host", "android", "ios", "all")]
    [string]$Target = "host"
)

$ErrorActionPreference = "Stop"
Push-Location (Join-Path $PSScriptRoot "..")

try {
    if ($Target -eq "host" -or $Target -eq "all") {
        cargo build --release -p remote-ffi
        cargo run -p remote-ffi --bin uniffi-bindgen -- generate --library target/release/remote_ffi.dll --language kotlin --out-dir ../android/app/src/main/java/com/universalremote/core/rust/generated
        cargo run -p remote-ffi --bin uniffi-bindgen -- generate --library target/release/remote_ffi.dll --language swift --out-dir ../ios/Sources/RemoteCore/Generated
    }

    if ($Target -eq "android" -or $Target -eq "all") {
        $androidTargets = @("aarch64-linux-android", "armv7-linux-androideabi", "x86_64-linux-android")
        foreach ($t in $androidTargets) {
            rustup target add $t
            cargo build --release -p remote-ffi --target $t
        }
    }

    if ($Target -eq "ios" -or $Target -eq "all") {
        Write-Host "Los targets Apple (aarch64-apple-ios, aarch64-apple-ios-sim) deben compilarse en macOS con core/scripts/build-targets.sh"
    }
} finally {
    Pop-Location
}
