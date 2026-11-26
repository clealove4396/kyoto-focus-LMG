param([switch]$Force)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$keyPath = Join-Path $root '.secrets/pixellab_api_key.txt'
$key = (Get-Content -LiteralPath $keyPath -Raw).Trim()
if (-not $key) { throw 'PixelLab API key is missing.' }

$api = 'https://api.pixellab.ai/v1/generate-image-pixflux'
$headers = @{ Authorization = "Bearer $key"; 'Content-Type' = 'application/json' }
$trees = Get-Content -LiteralPath (Join-Path $root 'src/TokyoFocusLMG/Assets/Data/trees.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$treeDir = Join-Path $root 'src/TokyoFocusLMG/Assets/Generated/Trees'
$uiDir = Join-Path $root 'src/TokyoFocusLMG/Assets/Generated/Ui'
$logPath = Join-Path $root 'tools/asset-generation.log'

function Write-Log([string]$message) {
    $line = "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $message"
    Write-Output $line
    Add-Content -LiteralPath $logPath -Value $line -Encoding utf8
}

function Invoke-PixelLab {
    param(
        [string]$OutPath,
        [string]$Description,
        [int]$Width,
        [int]$Height,
        [bool]$Transparent,
        [int]$Seed
    )

    if ((Test-Path -LiteralPath $OutPath) -and -not $Force) {
        Write-Log "skip $(Split-Path -Leaf $OutPath)"
        return
    }

    $body = @{
        description = $Description
        image_size = @{ width = $Width; height = $Height }
        no_background = $Transparent
        text_guidance_scale = 9
        seed = $Seed
    } | ConvertTo-Json -Depth 6 -Compress

    for ($attempt = 1; $attempt -le 5; $attempt++) {
        try {
            $response = Invoke-RestMethod -Method Post -Uri $api -Headers $headers -Body $body -TimeoutSec 240
            $base64 = [string]$response.image.base64
            $comma = $base64.IndexOf(',')
            if ($comma -ge 0) { $base64 = $base64.Substring($comma + 1) }
            [IO.File]::WriteAllBytes($OutPath, [Convert]::FromBase64String($base64))
            $cost = 0
            if ($null -ne $response.usage) { $cost = $response.usage.usd }
            Write-Log "saved $(Split-Path -Leaf $OutPath) cost=$cost"
            Start-Sleep -Milliseconds 350
            return
        }
        catch {
            $status = 0
            if ($_.Exception.Response) { $status = [int]$_.Exception.Response.StatusCode }
            if ($status -eq 401 -or $status -eq 402) { throw }
            if ($attempt -eq 5) { throw }
            Write-Log "retry $attempt $(Split-Path -Leaf $OutPath) status=$status"
            Start-Sleep -Seconds (5 * $attempt)
        }
    }
}

$seed = 3200
foreach ($tree in $trees) {
    $seed++
    $description = "A single mature $($tree.visual). Full isolated tree centered, natural asymmetrical branches, visible trunk and roots, Kyoto Japan, quiet Japanese woodblock-inspired pixel art, muted moss green vermilion ochre palette, crisp readable pixel clusters, clean silhouette, no ground shadow, no text, no border, transparent background."
    Invoke-PixelLab -OutPath (Join-Path $treeDir "$($tree.id).png") -Description $description -Width 160 -Height 192 -Transparent $true -Seed $seed
}

$uiAssets = @(
    @{
        File = 'garden_dawn.png'
        Description = 'Wide pixel art background of a quiet Kyoto machiya courtyard garden at dawn, wet stone path, moss, weathered stone lantern, maple branches at the edges, distant temple roof, no people, no text, no interface, muted ink green and warm parchment palette, 16-bit pixel art'
        Width = 320; Height = 200; Transparent = $false; Seed = 3901
    },
    @{
        File = 'washi.png'
        Description = 'Seamless subtle Japanese washi paper texture, warm ivory fibers, faint tea stains, no objects, no text, flat top-down texture, restrained pixel art'
        Width = 160; Height = 160; Transparent = $false; Seed = 3902
    },
    @{
        File = 'crest.png'
        Description = 'A small circular Japanese family crest icon with a stylized tree and two leaves, vermilion and dark ink, symmetric, clean pixel art, no text, transparent background'
        Width = 64; Height = 64; Transparent = $true; Seed = 3903
    },
    @{
        File = 'sprout.png'
        Description = 'A tiny two-leaf sapling sprout emerging from a small mound of dark mossy soil, front view, isolated, pixel art, transparent background, no text'
        Width = 48; Height = 48; Transparent = $true; Seed = 3904
    },
    @{
        File = 'seed.png'
        Description = 'A single small brown tree seed resting on a tiny mound of soil, front view, isolated, pixel art, transparent background, no text'
        Width = 32; Height = 32; Transparent = $true; Seed = 3905
    },
    @{
        File = 'interrupted.png'
        Description = 'A small withered bare sapling with drooping branches, front view, isolated, muted brown and grey pixel art, transparent background, melancholy but gentle, no text'
        Width = 64; Height = 80; Transparent = $true; Seed = 3906
    }
)

foreach ($asset in $uiAssets) {
    Invoke-PixelLab -OutPath (Join-Path $uiDir $asset.File) -Description $asset.Description -Width $asset.Width -Height $asset.Height -Transparent $asset.Transparent -Seed $asset.Seed
}

Write-Log 'asset generation complete'
