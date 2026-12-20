$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$root = Split-Path $PSScriptRoot
$tools = Join-Path $root '.tools\android'
New-Item -ItemType Directory -Force -Path $tools | Out-Null
function Get-AndroidArchive($url,$name,$hash) {
    $file = Join-Path $tools "$name.zip"
    Write-Host "Downloading $name"
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file
    if (!$hash -or $hash.Trim() -notmatch '^[a-f0-9]{64}$' -or (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $hash.Trim()) {
        throw "SHA256 mismatch for $name"
    }
    Expand-Archive -LiteralPath $file -DestinationPath "$tools\$name" -Force
}
if (!(Test-Path "$env:JAVA_HOME\bin\javac.exe")) {
    $javac = Get-Command javac.exe -ErrorAction SilentlyContinue
    if (!$javac) {
        $javac = Get-ChildItem "$tools\jdk" -Recurse -Filter javac.exe -ErrorAction SilentlyContinue | Select-Object -First 1
        if (!$javac) {
            Write-Host 'JDK 17 indiriliyor (Adoptium)'
            $release = Invoke-RestMethod 'https://api.adoptium.net/v3/assets/latest/17/hotspot?architecture=x64&image_type=jdk&os=windows'
            $pkg = $release[0].binary.package
            Get-AndroidArchive $pkg.link 'jdk' $pkg.checksum
            $javac = Get-ChildItem "$tools\jdk" -Recurse -Filter javac.exe | Select-Object -First 1
        }
        $env:JAVA_HOME = Split-Path (Split-Path $javac.FullName)
    } else { $env:JAVA_HOME = Split-Path (Split-Path $javac.Source) }
}
$env:Path = "$env:JAVA_HOME\bin;$env:Path"
$sdk = @($env:ANDROID_HOME,$env:ANDROID_SDK_ROOT,"$env:LOCALAPPDATA\Android\Sdk","$tools\sdk") |
    Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (!$sdk) { $sdk = "$tools\sdk" }
$env:ANDROID_HOME = $env:ANDROID_SDK_ROOT = $sdk
if (!(Test-Path "$sdk\platforms\android-35\android.jar") -or !(Test-Path "$sdk\build-tools\35.0.0\apksigner.bat")) {
    $manager = Get-ChildItem "$sdk\cmdline-tools" -Recurse -Filter sdkmanager.bat -ErrorAction SilentlyContinue | Select-Object -First 1
    if (!$manager) {
        if (!(Test-Path "$tools\cli\cmdline-tools\bin\sdkmanager.bat")) {
            Get-AndroidArchive 'https://dl.google.com/android/repository/commandlinetools-win-11076708_latest.zip' 'cli' '4d6931209eebb1bfb7c7e8b240a6a3cb3ab24479ea294f3539429574b1eec862'
        }
        $manager = Get-Item "$tools\cli\cmdline-tools\bin\sdkmanager.bat"
    }
    & $manager.FullName "--sdk_root=$sdk" 'platforms;android-35' 'build-tools;35.0.0' 'platform-tools'
    if ($LASTEXITCODE -ne 0 -or !(Test-Path "$sdk\platforms\android-35\android.jar")) { throw 'Android SDK kurulumu tamamlanamadi.' }
}
$gradle = "$tools\gradle\gradle-8.9\bin\gradle.bat"
if (!(Test-Path $gradle)) {
    $cmd = Get-Command gradle.bat -ErrorAction SilentlyContinue
    if ($cmd -and ((& $cmd.Source --version) -match '^Gradle 8\.9$')) { $gradle = $cmd.Source }
    else {
        $url = 'https://services.gradle.org/distributions/gradle-8.9-bin.zip'
        Invoke-WebRequest -UseBasicParsing "$url.sha256" -OutFile "$tools\gradle.sha256"
        $hash = (Get-Content -LiteralPath "$tools\gradle.sha256" -Raw).Trim()
        Get-AndroidArchive $url 'gradle' ([string]$hash)
    }
}
function Build-CrownsoidApk([string]$project) {
    & $gradle --no-daemon --console plain -p $project :app:verifyDebugProtocol :app:assembleDebug
    if ($LASTEXITCODE -ne 0) { throw 'Gradle derlemesi basarisiz. Yukaridaki gorev ve hata ayrintilarini inceleyin.' }
    $apk = "$project\app\build\outputs\apk\debug\app-debug.apk"
    & "$sdk\build-tools\35.0.0\apksigner.bat" verify --verbose $apk
    if ($LASTEXITCODE -ne 0) { throw 'APK signature check failed' }
    $manifest = & "$sdk\build-tools\35.0.0\aapt2.exe" dump badging $apk
    if ($LASTEXITCODE -ne 0 -or !($manifest -match "^minSdkVersion:'28'") -or
        !($manifest -match '^leanback-launchable-activity:') -or !($manifest -match '^launchable-activity:')) {
        throw 'Android 9 / TV manifest check failed'
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($apk)
    try {
        foreach ($arch in 'arm64-v8a','armeabi-v7a','x86','x86_64') {
            foreach ($lib in 'libcrown_input.so','libjingle_peerconnection_so.so') {
                if (!$zip.GetEntry("lib/$arch/$lib")) { throw "Missing $arch/$lib" }
            }
        }
    } finally { $zip.Dispose() }
    Copy-Item -LiteralPath $apk -Destination "$root\Android.apk" -Force
    Get-FileHash -LiteralPath "$root\Android.apk" | Format-List
}

# A Windows Java classpath can lose characters such as the ones in "Masaustu".
# Stage only source files and build settings, never previous build outputs.
if ($PSScriptRoot -match '[^\x00-\x7F]') {
    $parent = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
    $name = 'Crownsoid-' + [guid]::NewGuid().ToString('N')
    $stage = Join-Path $parent $name
    New-Item -ItemType Directory -Path "$stage\app" -Force | Out-Null
    try {
        foreach ($file in 'build.gradle','settings.gradle','gradle.properties') {
            Copy-Item -LiteralPath (Join-Path $PSScriptRoot $file) -Destination $stage
        }
        Copy-Item -LiteralPath "$PSScriptRoot\app\build.gradle" -Destination "$stage\app"
        Copy-Item -LiteralPath "$PSScriptRoot\app\src" -Destination "$stage\app" -Recurse
        Build-CrownsoidApk $stage
    } finally {
        $actual = (Resolve-Path -LiteralPath $stage).ProviderPath
        if ($actual -eq [IO.Path]::Combine($parent,$name) -and $name -match '^Crownsoid-[a-f0-9]{32}$') {
            Remove-Item -LiteralPath $actual -Recurse -Force
        }
    }
} else {
    Build-CrownsoidApk $PSScriptRoot
}
