# 收集 GPUI 0.3.0 预检的版本、环境与依赖证据到 evidence/version/。
$ErrorActionPreference = 'Continue'
$root = Split-Path -Parent $PSScriptRoot
$vdir = Join-Path $root 'evidence/version'
New-Item -ItemType Directory -Force -Path $vdir | Out-Null
$env:CARGO_HOME = Join-Path $root '.cargo-home'
Set-Location $root

# crates.io 元数据（可缺；失败不影响本地证据）
$h = @{ 'User-Agent' = 'liyunian-gpui-precheck (local experiment)' }
foreach ($name in @('gpui', 'gpui_platform_windows')) {
    $file = Join-Path $vdir "crates-io-$name-0.3.0.json"
    if (Test-Path $file) { continue }
    try {
        $j = Invoke-RestMethod -Uri "https://crates.io/api/v1/crates/$name/0.3.0" -Headers $h -TimeoutSec 60
        $j | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 $file
    } catch { Write-Output "crates.io 请求失败 $name : $($_.Exception.Message)" }
}
$listingFile = Join-Path $vdir 'crates-io-gpui.json'
if (Test-Path $listingFile) {
    $listing = Get-Content $listingFile -Raw | ConvertFrom-Json
    $v030 = $listing.versions | Where-Object { $_.num -eq '0.3.0' } | Select-Object -First 1
    $v030 | ConvertTo-Json -Depth 6 | Set-Content -Encoding utf8 (Join-Path $vdir 'crates-io-gpui-0.3.0-summary.json')
}

# cargo tree（gpui_precheck 的直接依赖与 gpui 相关传递依赖）
cargo tree --offline -p gpui-precheck --depth 1 2>&1 | Set-Content -Encoding utf8 (Join-Path $vdir 'cargo-tree-depth1.txt')
cargo tree --offline -p gpui-precheck -i gpui 2>&1 | Set-Content -Encoding utf8 (Join-Path $vdir 'cargo-tree-invert-gpui.txt')
cargo metadata --offline --format-version 1 --no-deps 2>&1 | Set-Content -Encoding utf8 (Join-Path $vdir 'cargo-metadata-workspace.json')

# Cargo.lock 里关键包的精确版本与校验和
$lock = Get-Content (Join-Path $root 'Cargo.lock') -Raw
$selected = @('gpui', 'gpui-macros', 'gpui_platform', 'gpui_platform_windows', 'gpui_renderer_d3d11', 'gpui_macros', 'gpui_scheduler', 'accesskit', 'accesskit_windows', 'taffy', 'icu_segmenter', 'windows', 'windows-core', 'unicode-segmentation')
$blocks = $lock -split '(?m)^\[\[package\]\]\s*$'
$out = @()
foreach ($b in $blocks) {
    if ($b -match '(?m)^name = "([^"]+)"') {
        $n = $Matches[1]
        if ($selected -contains $n) {
            $ver = if ($b -match '(?m)^version = "([^"]+)"') { $Matches[1] } else { '' }
            $ck = if ($b -match '(?m)^checksum = "([^"]+)"') { $Matches[1] } else { '' }
            $out += "$n $ver checksum=$ck"
        }
    }
}
$out | Set-Content -Encoding utf8 (Join-Path $vdir 'lock-packages.txt')

# 环境
$os = Get-CimInstance Win32_OperatingSystem
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$cs = Get-CimInstance Win32_ComputerSystem
$gpus = Get-CimInstance Win32_VideoController
$gpuText = ($gpus | ForEach-Object { "$($_.Name) driver=$($_.DriverVersion) res=$($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution)" }) -join '; '
$fontPath = 'C:/Windows/Fonts/NotoSansSC-VF.ttf'
$fontHash = (Get-FileHash $fontPath -Algorithm SHA256).Hash.ToLower()
$fontLen = (Get-Item $fontPath).Length
$webview = (Get-ChildItem 'C:/Program Files (x86)/Microsoft/EdgeWebView/Application' -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^\d+\.' } | Sort-Object Name -Descending | Select-Object -First 1).Name
$appliedDpi = (Get-ItemProperty 'HKCU:/Control Panel/Desktop/WindowMetrics' -ErrorAction SilentlyContinue).AppliedDPI
$lines = @(
    "OS: $($os.Caption) $($os.Version) build $($os.BuildNumber) $($os.OSArchitecture)",
    "CPU: $($cpu.Name) logical=$($cpu.NumberOfLogicalProcessors)",
    "RAM: $([math]::Round($cs.TotalPhysicalMemory / 1GB, 1)) GiB",
    "GPU: $gpuText",
    "Display scale: registry AppliedDPI=$appliedDpi (120 => 125%)",
    "Experiment toolchain (rustup active): $(rustup show active-toolchain 2>&1)",
    "rustc: $(rustc -V)",
    "cargo: $(cargo -V)",
    'Repo root rust-toolchain.toml pins 1.99.0; experiments/gpui/rust-toolchain.toml pins 1.101.0.',
    'GPUI 0.3.0 build on 1.99.0 fails: gpui-macros uses unstable std::str::trim_prefix_suffix (E0658). Installed 1.101.0 via rustup for this experiment (see logs/04-toolchain-install.log).',
    "Fixed font: $fontPath bytes=$fontLen sha256=$fontHash",
    "WebView2 runtime: $webview",
    "git: $(git -C $root rev-parse HEAD) branch=$(git -C $root rev-parse --abbrev-ref HEAD)",
    'Registry source (isolated CARGO_HOME): experiments/gpui/.cargo-home/registry/src/index.crates.io-1949cf8c6b5b557f/'
)
$lines | Set-Content -Encoding utf8 (Join-Path $vdir 'environment.txt')
(Get-FileHash (Join-Path $root 'Cargo.lock') -Algorithm SHA256).Hash.ToLower() | Set-Content -Encoding utf8 (Join-Path $vdir 'cargo-lock.sha256')
Write-Output 'version evidence collected'
