param([switch]$IncludeBuildOutputs)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$failures = New-Object System.Collections.Generic.List[string]
$secretPatterns = @(
    'pixl_[A-Za-z0-9]{16,}',
    'sk-[A-Za-z0-9_-]{20,}',
    '-----BEGIN (RSA |OPENSSH |EC )?PRIVATE KEY-----'
)

if (Test-Path -LiteralPath (Join-Path $root '.secrets')) {
    $failures.Add('The untracked .secrets directory is present. Remove it before publishing.')
}

foreach ($required in @(
    'LICENSE',
    'LICENSES\OFL-1.1.txt',
    'LICENSES\CC-BY-4.0.txt',
    'ASSETS.md',
    'THIRD_PARTY_NOTICES.md',
    'SECURITY.md',
    'src\KyotoFocusLMG\Assets\Fonts\NotoSansCJKsc-Regular.otf',
    'src\KyotoFocusLMG\Assets\Fonts\NotoSerifCJKsc-Regular.otf'
)) {
    if (-not (Test-Path -LiteralPath (Join-Path $root $required))) {
        $failures.Add("Missing required open-source file: $required")
    }
}

$stylesPath = Join-Path $root 'src\KyotoFocusLMG\Assets\Styles.xaml'
if (Test-Path -LiteralPath $stylesPath) {
    $styles = Get-Content -LiteralPath $stylesPath -Raw -Encoding UTF8
    foreach ($font in @('Noto Sans CJK SC', 'Noto Serif CJK SC')) {
        if (-not $styles.Contains($font)) {
            $failures.Add("Expected bundled font reference missing: $font")
        }
    }
    if ($styles -match 'Yu Mincho|Yu Gothic|Microsoft YaHei|SimSun|Segoe UI|Georgia') {
        $failures.Add('Styles.xaml still references a proprietary system font.')
    }
}

$excludeDirectories = @('.git', '.vs', 'artifacts')
if (-not $IncludeBuildOutputs) {
    $excludeDirectories += @('bin', 'obj', 'publish')
}

$binarySkipExtensions = @('.png', '.jpg', '.jpeg', '.gif', '.ico', '.otf', '.ttf', '.woff', '.woff2', '.pdb')
$files = Get-ChildItem -LiteralPath $root -Recurse -File -Force | Where-Object {
    $relative = $_.FullName.Substring($root.Length).TrimStart('\')
    $segments = $relative -split '\\'
    $insideExcluded = $false
    foreach ($segment in $segments) {
        if ($excludeDirectories -contains $segment) {
            $insideExcluded = $true
            break
        }
    }
    -not $insideExcluded -and ($IncludeBuildOutputs -or $binarySkipExtensions -notcontains $_.Extension.ToLowerInvariant())
}

foreach ($file in $files) {
    if ($file.FullName -eq $PSCommandPath) {
        continue
    }

    if ($file.Extension -ieq '.zip') {
        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive = [System.IO.Compression.ZipFile]::OpenRead($file.FullName)
        try {
            foreach ($entry in $archive.Entries) {
                if ($binarySkipExtensions -contains [IO.Path]::GetExtension($entry.FullName).ToLowerInvariant()) {
                    continue
                }
                $reader = New-Object IO.StreamReader($entry.Open(), [Text.Encoding]::UTF8, $true)
                try {
                    $content = $reader.ReadToEnd()
                    foreach ($pattern in $secretPatterns) {
                        if ($content -match $pattern) {
                            $failures.Add("Potential secret in archive entry: $($file.Name):$($entry.FullName)")
                        }
                    }
                }
                finally {
                    $reader.Dispose()
                }
            }
        }
        finally {
            $archive.Dispose()
        }
        continue
    }

    $bytes = [IO.File]::ReadAllBytes($file.FullName)
    $content = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
    foreach ($pattern in $secretPatterns) {
        if ($content -match $pattern) {
            $failures.Add("Potential secret in file: $($file.FullName.Substring($root.Length + 1))")
        }
    }
}

if ($failures.Count -gt 0) {
    Write-Host 'Open-source checks failed:' -ForegroundColor Red
    $failures | ForEach-Object { Write-Host " - $_" -ForegroundColor Red }
    exit 1
}

Write-Host 'Open-source checks passed: no key patterns, bundled fonts, and license files verified.' -ForegroundColor Green
