# Builds the Android app: dist\RepoRoost-Android-<version>.apk (signed, installable).
#
# Needs: Rust (rustup), a JDK 17+, and the Android SDK with build-tools, platforms;android-34 (or newer)
# and an NDK. No Gradle or Android Studio: the APK is put together with the SDK's own tools.
# The signing key is created on the first run in android\signing\ - keep a copy of that folder:
# without the same key, phones that have the app cannot install an update.

$ErrorActionPreference = 'Continue'
$android = $PSScriptRoot
$root = Split-Path -Parent $android
Set-Location $root

function Fail([string]$msg) {
    Write-Host ""
    Write-Host "[X] $msg" -ForegroundColor Red
    exit 1
}
function Step([string]$msg) { Write-Host ""; Write-Host $msg -ForegroundColor Cyan }
function Run([string]$exe, [string[]]$arguments) {
    & $exe @arguments
    if ($LASTEXITCODE -ne 0) { Fail "$(Split-Path -Leaf $exe) failed (exit code $LASTEXITCODE)." }
}
function Newest([string]$dir, [string]$filter = '*') {
    if (-not (Test-Path $dir)) { return $null }
    Get-ChildItem $dir -Directory -Filter $filter | Sort-Object { try { [version]($_.Name -replace '^android-', '' -replace '-.*$', '') } catch { [version]'0.0' } } | Select-Object -Last 1
}

# --- tools -------------------------------------------------------------------------------------
$sdk = @($env:ANDROID_HOME, $env:ANDROID_SDK_ROOT, (Join-Path $env:LOCALAPPDATA 'Android\Sdk')) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
if (-not $sdk) { Fail "Android SDK not found. Install it (Android Studio, or the command-line tools) or set ANDROID_HOME." }
$bt = Newest (Join-Path $sdk 'build-tools')
if (-not $bt) { Fail "No Android build-tools in $sdk. Run: sdkmanager ""build-tools;34.0.0""" }
$platform = Get-ChildItem (Join-Path $sdk 'platforms') -Directory -Filter 'android-*' -ErrorAction SilentlyContinue |
    Where-Object { ($_.Name -replace 'android-', '') -match '^\d+$' -and [int]($_.Name -replace 'android-', '') -ge 34 -and (Test-Path (Join-Path $_.FullName 'android.jar')) } |
    Sort-Object { [int]($_.Name -replace 'android-', '') } | Select-Object -Last 1
if (-not $platform) { Fail "Android platform 34 or newer not found. Run: sdkmanager ""platforms;android-34""" }
$androidJar = Join-Path $platform.FullName 'android.jar'
$ndk = if ($env:ANDROID_NDK_HOME -and (Test-Path $env:ANDROID_NDK_HOME)) { Get-Item $env:ANDROID_NDK_HOME } else { Newest (Join-Path $sdk 'ndk') }
if (-not $ndk) { Fail "Android NDK not found. Run: sdkmanager ""ndk;29.0.14206865""" }
$clangDir = Join-Path $ndk.FullName 'toolchains\llvm\prebuilt\windows-x86_64\bin'
$javac = if ($env:JAVA_HOME -and (Test-Path (Join-Path $env:JAVA_HOME 'bin\javac.exe'))) { Join-Path $env:JAVA_HOME 'bin\javac.exe' } else { (Get-Command javac -ErrorAction SilentlyContinue).Source }
if (-not $javac) { Fail "No JDK found (javac). Install a JDK 17 or newer, e.g. Eclipse Temurin." }
$keytool = Join-Path (Split-Path $javac) 'keytool.exe'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Fail "Rust is not installed (cargo not found). Install it from https://rustup.rs" }

$aapt2 = Join-Path $bt.FullName 'aapt2.exe'
$d8 = Join-Path $bt.FullName 'd8.bat'
$zipalign = Join-Path $bt.FullName 'zipalign.exe'
$apksigner = Join-Path $bt.FullName 'apksigner.bat'

$minSdk = 26
$targetSdk = 34

# --- version (the Android app's own, in android/rust/Cargo.toml) -------------------------------
$m = Select-String -Path (Join-Path $android 'rust\Cargo.toml') -Pattern '^version = "(\d+)\.(\d+)\.(\d+)"' | Select-Object -First 1
if (-not $m) { Fail "Could not read a version like 1.0.0 from android\rust\Cargo.toml." }
$g = $m.Matches[0].Groups
$version = "$($g[1].Value).$($g[2].Value).$($g[3].Value)"
$versionCode = [int]$g[1].Value * 10000 + [int]$g[2].Value * 100 + [int]$g[3].Value

Write-Host "=============================================="
Write-Host " RepoRoost for Android - build $version (code $versionCode)"
Write-Host "=============================================="
Write-Host " SDK:          $sdk"
Write-Host " build-tools:  $($bt.Name)   platform: $($platform.Name)   NDK: $($ndk.Name)"
Write-Host " JDK:          $javac"

$out = Join-Path $android 'build'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out | Out-Null

# --- 1. tests ----------------------------------------------------------------------------------
Step "[1/6] Running the logic tests ..."
Run cargo @('test', '-p', 'reporoost-core', '--locked', '--quiet')

# --- 2. Rust core for each phone CPU type -------------------------------------------------------
Step "[2/6] Building the core for Android (arm64, arm32, x86_64) ..."
$targets = @(
    @{ Triple = 'aarch64-linux-android';   Abi = 'arm64-v8a';   Clang = "aarch64-linux-android$minSdk-clang.cmd" },
    @{ Triple = 'armv7-linux-androideabi'; Abi = 'armeabi-v7a'; Clang = "armv7a-linux-androideabi$minSdk-clang.cmd" },
    @{ Triple = 'x86_64-linux-android';    Abi = 'x86_64';      Clang = "x86_64-linux-android$minSdk-clang.cmd" }
)
$installed = (& rustup target list --installed) -join "`n"
foreach ($t in $targets) {
    if ($installed -notmatch [regex]::Escape($t.Triple)) { Run rustup @('target', 'add', $t.Triple) }
    $linker = Join-Path $clangDir $t.Clang
    if (-not (Test-Path $linker)) { Fail "NDK linker not found: $linker" }
    $envName = 'CARGO_TARGET_' + ($t.Triple.ToUpper() -replace '-', '_') + '_LINKER'
    Set-Item -Path "env:$envName" -Value $linker
    Run cargo @('build', '--release', '--locked', '-p', 'reporoost-android', '--target', $t.Triple)
    $libDir = Join-Path $out "lib\$($t.Abi)"
    New-Item -ItemType Directory -Force $libDir | Out-Null
    Copy-Item (Join-Path $root "target\$($t.Triple)\release\libreporoost_android.so") $libDir
}

# --- 3. resources ------------------------------------------------------------------------------
Step "[3/6] Compiling resources ..."
$app = Join-Path $android 'app'
Run $aapt2 @('compile', '--dir', (Join-Path $app 'res'), '-o', (Join-Path $out 'res.zip'))
$gen = Join-Path $out 'gen'
New-Item -ItemType Directory -Force $gen | Out-Null
$baseApk = Join-Path $out 'base.apk'
Run $aapt2 @('link', '-o', $baseApk, '-I', $androidJar, '--manifest', (Join-Path $app 'AndroidManifest.xml'), '--java', $gen,
    '--min-sdk-version', "$minSdk", '--target-sdk-version', "$targetSdk", '--version-code', "$versionCode", '--version-name', $version,
    (Join-Path $out 'res.zip'))

# --- 4. Java -> dex ----------------------------------------------------------------------------
Step "[4/6] Compiling the Java code ..."
$classes = Join-Path $out 'classes'
New-Item -ItemType Directory -Force $classes | Out-Null
# core-lambda-stubs.jar (from build-tools) lets javac compile lambdas against android.jar; d8 desugars them.
$bootCp = $androidJar + ';' + (Join-Path $bt.FullName 'core-lambda-stubs.jar')
$sources = @(Get-ChildItem (Join-Path $app 'java') -Recurse -Filter *.java) + @(Get-ChildItem $gen -Recurse -Filter *.java) | ForEach-Object { $_.FullName }
Run $javac (@('-encoding', 'UTF-8', '-source', '8', '-target', '8', '-Xlint:-options', '-Xlint:deprecation', '-bootclasspath', $bootCp, '-d', $classes) + $sources)
$dexDir = Join-Path $out 'dex'
New-Item -ItemType Directory -Force $dexDir | Out-Null
$classFiles = Get-ChildItem $classes -Recurse -Filter *.class | ForEach-Object { $_.FullName }
Run $d8 (@('--release', '--min-api', "$minSdk", '--lib', $androidJar, '--output', $dexDir) + $classFiles)

# --- 5. package --------------------------------------------------------------------------------
Step "[5/6] Packaging ..."
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open($baseApk, [System.IO.Compression.ZipArchiveMode]::Update)
try {
    [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, (Join-Path $dexDir 'classes.dex'), 'classes.dex')
    foreach ($t in $targets) {
        $so = Join-Path $out "lib\$($t.Abi)\libreporoost_android.so"
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $so, "lib/$($t.Abi)/libreporoost_android.so")
    }
} finally { $zip.Dispose() }
# Android 11+ refuses an APK whose resources.arsc is compressed.
$zip = [System.IO.Compression.ZipFile]::OpenRead($baseApk)
try {
    $arsc = $zip.GetEntry('resources.arsc')
    if (-not $arsc -or $arsc.CompressedLength -ne $arsc.Length) { Fail "resources.arsc is missing or compressed in the APK." }
} finally { $zip.Dispose() }
$aligned = Join-Path $out 'aligned.apk'
Run $zipalign @('-f', '-p', '4', $baseApk, $aligned)

# --- 6. sign -----------------------------------------------------------------------------------
Step "[6/6] Signing ..."
$signDir = Join-Path $android 'signing'
$ks = Join-Path $signDir 'reporoost.jks'
$props = Join-Path $signDir 'keystore.properties'
if (-not (Test-Path $ks)) {
    New-Item -ItemType Directory -Force $signDir | Out-Null
    $pass = ([guid]::NewGuid().ToString('N') + [guid]::NewGuid().ToString('N')).Substring(0, 32)
    Run $keytool @('-genkeypair', '-keystore', $ks, '-storetype', 'PKCS12', '-alias', 'reporoost', '-keyalg', 'RSA', '-keysize', '3072',
        '-validity', '10000', '-dname', 'CN=RepoRoost', '-storepass', $pass, '-keypass', $pass)
    Set-Content -Path $props -Encoding ASCII -Value "password=$pass"
    Write-Host "Created a new signing key: $ks" -ForegroundColor Yellow
    Write-Host "BACK UP the android\signing folder. Updates must be signed with this same key." -ForegroundColor Yellow
}
$pass = (Get-Content $props | Where-Object { $_ -match '^password=' } | Select-Object -First 1) -replace '^password=', ''
if (-not $pass) { Fail "No password=... line in $props" }
$dist = Join-Path $root 'dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$apk = Join-Path $dist "RepoRoost-Android-$version.apk"
Run $apksigner @('sign', '--ks', $ks, '--ks-key-alias', 'reporoost', '--ks-pass', "pass:$pass", '--out', $apk, $aligned)
Run $apksigner @('verify', $apk)
Remove-Item "$apk.idsig" -ErrorAction SilentlyContinue
$hash = (Get-FileHash $apk -Algorithm SHA256).Hash.ToLower()
Set-Content -Path "$apk.sha256" -Encoding ASCII -Value "$hash  RepoRoost-Android-$version.apk"

Write-Host ""
Write-Host "=============================================="
Write-Host " DONE"
Write-Host "  $apk"
Write-Host "  Size: $((Get-Item $apk).Length) bytes   SHA-256: $hash"
Write-Host "=============================================="
exit 0
