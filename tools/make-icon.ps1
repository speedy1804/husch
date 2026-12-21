# Zeichnet das Husch-Icon und schreibt assets/husch.ico (und optional eine PNG-Vorschau).
param([string]$Preview)
Add-Type -AssemblyName System.Drawing
function New-IconPng([int]$s) {
    $bmp = [Drawing.Bitmap]::new($s, $s)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = 'AntiAlias'; $g.PixelOffsetMode = 'HighQuality'
    $g.ScaleTransform($s / 64.0, $s / 64.0)
    $r = 30; $m = 2; $e = 62 - $r
    $p = [Drawing.Drawing2D.GraphicsPath]::new()
    $p.AddArc($m, $m, $r, $r, 180, 90); $p.AddArc($e, $m, $r, $r, 270, 90)
    $p.AddArc($e, $e, $r, $r, 0, 90); $p.AddArc($m, $e, $r, $r, 90, 90); $p.CloseFigure()
    $b = [Drawing.Drawing2D.LinearGradientBrush]::new([Drawing.PointF]::new(0, 0), [Drawing.PointF]::new(64, 64),
        [Drawing.Color]::FromArgb(20, 184, 166), [Drawing.Color]::FromArgb(30, 64, 175))
    $g.FillPath($b, $p)
    $w = if ($s -le 24) { 7.5 } else { 6 }
    $pen = [Drawing.Pen]::new([Drawing.Color]::White, $w)
    $pen.StartCap = 'Round'; $pen.EndCap = 'Round'; $pen.LineJoin = 'Round'
    # Pfeilspitze und zwei Windstriche: "husch, weg"
    $g.DrawLines($pen, [Drawing.PointF[]]@([Drawing.PointF]::new(36, 18), [Drawing.PointF]::new(50, 32), [Drawing.PointF]::new(36, 46)))
    $g.DrawLine($pen, 14, 25, 30, 25)
    $g.DrawLine($pen, 20, 39, 30, 39)
    $g.Dispose()
    $ms = [IO.MemoryStream]::new(); $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    , $ms.ToArray()
}
$sizes = 16, 20, 24, 32, 40, 48, 64, 256
$png = @{}; foreach ($s in $sizes) { $png[$s] = New-IconPng $s }
$out = [IO.MemoryStream]::new(); $w = [IO.BinaryWriter]::new($out)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$sizes.Count)
$off = 6 + 16 * $sizes.Count
foreach ($s in $sizes) {
    $d = [byte]($s % 256); $w.Write($d); $w.Write($d); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]$png[$s].Length); $w.Write([uint32]$off)
    $off += $png[$s].Length
}
foreach ($s in $sizes) { $w.Write([byte[]]$png[$s]) }
[IO.File]::WriteAllBytes((Join-Path $PSScriptRoot '../assets/husch.ico'), $out.ToArray())
if ($Preview) { [IO.File]::WriteAllBytes($Preview, [byte[]]$png[256]) }
