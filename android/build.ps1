<#
.SYNOPSIS
    Build the Android APK on Windows inside e:\Desktop\Music: Rust libraries via cargo-ndk,
    then the Android APK with Gradle.
.EXAMPLE
    .\android\build.ps1 debug
    .\android\build.ps1 release
    .\android\build.ps1 debug -Install -Abis arm64-v8a
#>
param(
    [ValidateSet('debug', 'release', 'both')]
    [string]$Profile = 'debug',
    [switch]$Install,
    [string[]]$Abis
)

$ErrorActionPreference = 'Stop'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $Here
$MusicRoot = Split-Path -Parent $RepoRoot

$envScript = Join-Path $MusicRoot 'env.ps1'
if (Test-Path $envScript) {
    . $envScript
}

if (-not $env:ANDROID_HOME -or -not (Test-Path $env:ANDROID_HOME)) {
    throw "ANDROID_HOME is not set or missing ($($env:ANDROID_HOME))"
}
if (-not $env:ANDROID_NDK_HOME -or -not (Test-Path $env:ANDROID_NDK_HOME)) {
    throw "ANDROID_NDK_HOME is not set or missing under $($env:ANDROID_HOME)\ndk"
}

$llvmPrebuilt = Get-ChildItem -Directory (Join-Path $env:ANDROID_NDK_HOME 'toolchains\llvm\prebuilt') | Select-Object -First 1
$stripExe = $null
if ($llvmPrebuilt) {
    $candidate = Join-Path $llvmPrebuilt.FullName 'bin\llvm-strip.exe'
    if (Test-Path $candidate) { $stripExe = $candidate }
    $clangRes = Get-ChildItem -Directory (Join-Path $llvmPrebuilt.FullName 'lib\clang') | Select-Object -First 1
    if ($clangRes -and (Test-Path (Join-Path $clangRes.FullName 'include'))) {
        $clangInc = ($clangRes.FullName -replace '\\', '/') + '/include'
        if ($env:C_INCLUDE_PATH) { $env:C_INCLUDE_PATH = "$($env:C_INCLUDE_PATH):$clangInc" }
        else { $env:C_INCLUDE_PATH = $clangInc }
    }
}

$profiles = if ($Profile -eq 'both') { @('debug', 'release') } else { @($Profile) }

# Remove legacy shared jniLibs so debug and release native libs stay isolated.
$legacyJni = Join-Path $Here 'app\src\main\jniLibs'
if (Test-Path $legacyJni) {
    Remove-Item -Recurse -Force $legacyJni
}

$versionProps = @{}
if (Test-Path (Join-Path $Here 'version.properties')) {
    Get-Content (Join-Path $Here 'version.properties') | ForEach-Object {
        if ($_ -match '^([^#=]+)=(.*)$') {
            $versionProps[$matches[1].Trim()] = $matches[2].Trim()
        }
    }
}

$env:YTM_ANDROID_COMMIT = if ($env:YTM_ANDROID_COMMIT) { $env:YTM_ANDROID_COMMIT } else {
    try { (& git -C $RepoRoot rev-parse HEAD 2>$null).Trim() } catch { '' }
}
$env:YTM_ANDROID_BUILT_AT = if ($env:YTM_ANDROID_BUILT_AT) { $env:YTM_ANDROID_BUILT_AT } else {
    [DateTimeOffset]::UtcNow.ToUnixTimeSeconds().ToString()
}
if (-not $env:YTM_ANDROID_VERSION_NAME) { $env:YTM_ANDROID_VERSION_NAME = $versionProps['versionName'] }
if (-not $env:YTM_ANDROID_VERSION_CODE) { $env:YTM_ANDROID_VERSION_CODE = $versionProps['versionCode'] }

foreach ($variant in $profiles) {
    $targetAbis = if ($Abis -and $Abis.Count -gt 0) { $Abis } elseif ($variant -eq 'release') { @('arm64-v8a') } else { @('arm64-v8a', 'x86_64') }
    $jniDir = Join-Path $Here "app\src\$variant\jniLibs"
    if (Test-Path $jniDir) { Remove-Item -Recurse -Force $jniDir }

    $cargoArgs = @('ndk')
    foreach ($abi in $targetAbis) { $cargoArgs += @('-t', $abi) }
    $cargoArgs += @('-P', '33', '-o', $jniDir, 'build', '--lib')
    if ($variant -eq 'release') {
        $cargoArgs += @('--profile', 'android')
    }

    Push-Location $RepoRoot
    try {
        & cargo @cargoArgs
        if ($LASTEXITCODE -ne 0) { throw "cargo ndk failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }

    if ($stripExe) {
        Get-ChildItem -Recurse -File $jniDir -Filter 'libytm_rs.so' | ForEach-Object {
            & $stripExe --strip-debug $_.FullName
        }
    }

    $apk = Join-Path $Here "app\build\outputs\apk\$variant\app-$variant.apk"
    if (Test-Path $apk) { Remove-Item -Force $apk }

    $task = 'assemble' + $variant.Substring(0, 1).ToUpper() + $variant.Substring(1)
    Push-Location $Here
    try {
        & (Join-Path $Here 'gradlew.bat') --quiet $task
        if ($LASTEXITCODE -ne 0) { throw "gradlew $task failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }

    $sizeMb = [Math]::Round((Get-Item $apk).Length / 1MB, 2)
    Write-Host "APK ($variant): $apk ($sizeMb MB)"

    if ($Install) {
        & adb install -r $apk
        if ($LASTEXITCODE -ne 0) { throw "adb install failed with exit code $LASTEXITCODE" }
    }
}
