Add-Type -AssemblyName System.Drawing
foreach ($name in @('banner','icon')) {
    $wide = $name -eq 'banner'
    $size = if ($wide) { @(320,180) } else { @(96,96) }
    $img = [Drawing.Bitmap]::new($size[0],$size[1])
    $g = [Drawing.Graphics]::FromImage($img)
    $g.SmoothingMode = 'AntiAlias'
    $g.TextRenderingHint = 'AntiAliasGridFit'
    $g.Clear([Drawing.ColorTranslator]::FromHtml('#0D1526'))
    $paint = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#66F0C5'))
    if ($wide) { $g.TranslateTransform(112,7) }
    $g.FillPolygon($paint, [Drawing.Point[]]@(
        [Drawing.Point]::new(10,26),[Drawing.Point]::new(33,43),
        [Drawing.Point]::new(48,17),[Drawing.Point]::new(63,43),
        [Drawing.Point]::new(86,26),[Drawing.Point]::new(77,65),
        [Drawing.Point]::new(19,65)))
    $g.FillRectangle($paint,20,70,56,6)
    if ($wide) {
        $g.ResetTransform()
        $font = [Drawing.Font]::new('Segoe UI',35,[Drawing.FontStyle]::Bold,[Drawing.GraphicsUnit]::Pixel)
        $g.DrawString('Crownsoid',$font,[Drawing.Brushes]::White,(320-$g.MeasureString('Crownsoid',$font).Width)/2,94)
        $font.Dispose()
    }
    $img.Save((Join-Path $PSScriptRoot "app/src/main/res/drawable-xhdpi/$name.png"),[Drawing.Imaging.ImageFormat]::Png)
    $paint.Dispose()
    $g.Dispose()
    $img.Dispose()
}
