param([switch]$Force)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$root = Split-Path -Parent $PSScriptRoot
$key = (Get-Content -LiteralPath (Join-Path $root '.secrets/pixellab_api_key.txt') -Raw).Trim()
if (-not $key) { throw 'PixelLab API key is missing.' }

$api = 'https://api.pixellab.ai/v1/generate-image-pixflux'
$headers = @{ Authorization = "Bearer $key"; 'Content-Type' = 'application/json' }
$rawDir = Join-Path $root 'tools/growth-raw'
$outDir = Join-Path $root 'src/TokyoFocusLMG/Assets/Generated/Growth'
$logPath = Join-Path $root 'tools/growth-assets.log'
New-Item -ItemType Directory -Force -Path $rawDir, $outDir | Out-Null

$variants = @(
    @{
        Key = 'green'
        Sapling = 'A tiny young green broadleaf tree sapling, only one thin brown stem with four small fresh green leaves, knee-high, no branches, no trunk, no canopy, no flowers, isolated full plant, centered low in frame, pixel art, transparent background, no text.'
        Medium = 'A young green broadleaf tree about three meters tall, slender brown trunk, sparse fresh green leaves, small developing canopy, clearly immature, no flowers, isolated full tree, front view, pixel art, transparent background, no text.'
    },
    @{
        Key = 'red'
        Sapling = 'A tiny young Japanese maple sapling, only one thin brown stem with four small red-orange autumn leaves, knee-high, no branches, no trunk, no canopy, isolated full plant, centered low in frame, pixel art, transparent background, no text.'
        Medium = 'A young Japanese maple tree about three meters tall, slender brown trunk, sparse red-orange autumn leaves, small developing canopy, clearly immature, isolated full tree, front view, pixel art, transparent background, no text.'
    },
    @{
        Key = 'gold'
        Sapling = 'A tiny young ginkgo sapling, only one thin brown stem with four small golden yellow fan-shaped leaves, knee-high, no branches, no trunk, no canopy, isolated full plant, centered low in frame, pixel art, transparent background, no text.'
        Medium = 'A young ginkgo tree about three meters tall, slender brown trunk, sparse golden yellow leaves, small developing canopy, clearly immature, isolated full tree, front view, pixel art, transparent background, no text.'
    },
    @{
        Key = 'evergreen'
        Sapling = 'A tiny young broadleaf evergreen sapling, only one thin brown stem with five small glossy dark green leaves, knee-high, no branches, no trunk, no canopy, no fruit, isolated full plant, centered low in frame, pixel art, transparent background, no text.'
        Medium = 'A young broadleaf evergreen tree about three meters tall, slender brown trunk, glossy dark green leaves, compact developing canopy, clearly immature, no fruit, isolated full tree, front view, pixel art, transparent background, no text.'
    },
    @{
        Key = 'conifer'
        Sapling = 'A tiny young cedar seedling, only one short brown stem with soft dark green needles, knee-high, no branches, no trunk, no mature canopy, isolated full plant, centered low in frame, pixel art, transparent background, no text.'
        Medium = 'A young cedar tree about three meters tall, straight slender brown trunk, small conical dark green needle canopy, clearly immature, isolated full tree, front view, pixel art, transparent background, no text.'
    },
    @{
        Key = 'blossom'
        Sapling = 'A tiny young flowering cherry sapling, one thin brown stem with a few small fresh green leaves and three tiny pale pink buds, knee-high, no branches, no trunk, no canopy, isolated full plant, centered low in frame, pixel art, transparent background, no text.'
        Medium = 'A young flowering cherry tree about three meters tall, slender brown trunk, sparse fresh green leaves and a few pale pink blossoms, small developing canopy, clearly immature, isolated full tree, front view, pixel art, transparent background, no text.'
    }
)

function Write-Log([string]$message) {
    $line = "$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') $message"
    Write-Output $line
    Add-Content -LiteralPath $logPath -Value $line -Encoding utf8
}

function Invoke-PixelLab {
    param([string]$OutPath, [string]$Description, [int]$Width, [int]$Height, [int]$Seed)

    if ((Test-Path -LiteralPath $OutPath) -and -not $Force) {
        Write-Log "skip $(Split-Path -Leaf $OutPath)"
        return
    }

    $body = @{
        description = $Description
        image_size = @{ width = $Width; height = $Height }
        no_background = $true
        text_guidance_scale = 12
        seed = $Seed
    } | ConvertTo-Json -Depth 6 -Compress

    for ($attempt = 1; $attempt -le 5; $attempt++) {
        try {
            $response = Invoke-RestMethod -Method Post -Uri $api -Headers $headers -Body $body -TimeoutSec 240
            $base64 = [string]$response.image.base64
            $comma = $base64.IndexOf(',')
            if ($comma -ge 0) { $base64 = $base64.Substring($comma + 1) }
            [IO.File]::WriteAllBytes($OutPath, [Convert]::FromBase64String($base64))
            Write-Log "saved $(Split-Path -Leaf $OutPath) cost=$($response.usage.usd)"
            Start-Sleep -Milliseconds 300
            return
        }
        catch {
            $status = 0
            if ($_.Exception.Response) { $status = [int]$_.Exception.Response.StatusCode }
            if ($status -eq 401 -or $status -eq 402 -or $attempt -eq 5) { throw }
            Write-Log "retry $attempt $(Split-Path -Leaf $OutPath) status=$status"
            Start-Sleep -Seconds (6 * $attempt)
        }
    }
}

function Compose-On-Canvas {
    param([string]$SourcePath, [string]$DestinationPath, [int]$Width, [int]$Height, [int]$BottomMargin)

    $source = [System.Drawing.Image]::FromFile($SourcePath)
    try {
        $canvas = New-Object System.Drawing.Bitmap 160, 192
        $graphics = [System.Drawing.Graphics]::FromImage($canvas)
        try {
            $graphics.Clear([System.Drawing.Color]::Transparent)
            $graphics.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
            $graphics.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
            $x = [int]([Math]::Floor((160 - $Width) / 2))
            $y = 192 - $Height - $BottomMargin
            $graphics.DrawImage($source, $x, $y, $Width, $Height)
        }
        finally {
            $graphics.Dispose()
        }
        $canvas.Save($DestinationPath, [System.Drawing.Imaging.ImageFormat]::Png)
        $canvas.Dispose()
    }
    finally {
        $source.Dispose()
    }
}

$seed = 7100
foreach ($variant in $variants) {
    $seed++
    $saplingRaw = Join-Path $rawDir "sapling_$($variant.Key).png"
    Invoke-PixelLab -OutPath $saplingRaw -Description $variant.Sapling -Width 64 -Height 64 -Seed $seed
    Compose-On-Canvas -SourcePath $saplingRaw -DestinationPath (Join-Path $outDir "sapling_$($variant.Key).png") -Width 64 -Height 64 -BottomMargin 8

    $seed++
    $mediumRaw = Join-Path $rawDir "medium_$($variant.Key).png"
    Invoke-PixelLab -OutPath $mediumRaw -Description $variant.Medium -Width 96 -Height 128 -Seed $seed
    Compose-On-Canvas -SourcePath $mediumRaw -DestinationPath (Join-Path $outDir "medium_$($variant.Key).png") -Width 96 -Height 128 -BottomMargin 5
}

Write-Log 'growth assets complete'
