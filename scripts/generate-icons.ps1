# Generate PNG size set from assets/icon1024.png. Keeps the TypeScript icon.ico.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$src = Join-Path $root "assets\icon1024.png"
if (-not (Test-Path $src)) {
    throw "Missing $src"
}
Add-Type -AssemblyName System.Drawing
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256
$source = [System.Drawing.Image]::FromFile($src)
try {
    foreach ($size in $sizes) {
        $bmp = New-Object System.Drawing.Bitmap $size, $size
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
        $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
        $g.Clear([System.Drawing.Color]::Transparent)
        $g.DrawImage($source, 0, 0, $size, $size)
        $out = Join-Path $root ("assets\icon-{0}.png" -f $size)
        $bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose()
        $bmp.Dispose()
        Write-Output "wrote $out"
    }
} finally {
    $source.Dispose()
}

$magick = Get-Command magick -ErrorAction SilentlyContinue
if ($magick) {
    $ico = Join-Path $root "assets\icon.ico"
    $pngs = $sizes | ForEach-Object { Join-Path $root ("assets\icon-{0}.png" -f $_) }
    & magick @pngs $ico
    Write-Output "wrote $ico"
} else {
    Write-Output "kept existing assets\icon.ico (ImageMagick not found)"
}
