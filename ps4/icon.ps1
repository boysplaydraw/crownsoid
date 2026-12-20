Add-Type -AssemblyName System.Drawing
$img = [Drawing.Bitmap]::new(512,512,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [Drawing.Graphics]::FromImage($img)
$g.SmoothingMode = 'AntiAlias'
$g.TextRenderingHint = 'AntiAliasGridFit'
$g.Clear([Drawing.ColorTranslator]::FromHtml('#0D1526'))
$paint = [Drawing.SolidBrush]::new([Drawing.ColorTranslator]::FromHtml('#65EFD1'))
$g.TranslateTransform(112,62)
$g.ScaleTransform(3,3)
$g.FillPolygon($paint, [Drawing.Point[]]@(
    [Drawing.Point]::new(10,26),[Drawing.Point]::new(33,43),
    [Drawing.Point]::new(48,17),[Drawing.Point]::new(63,43),
    [Drawing.Point]::new(86,26),[Drawing.Point]::new(77,65),
    [Drawing.Point]::new(19,65)))
$g.FillRectangle($paint,20,70,56,6)
$g.ResetTransform()
$font = [Drawing.Font]::new('Segoe UI',61,[Drawing.FontStyle]::Bold,[Drawing.GraphicsUnit]::Pixel)
$g.DrawString('Crownsoid',$font,[Drawing.Brushes]::White,(512-$g.MeasureString('Crownsoid',$font).Width)/2,326)
$img.Save((Join-Path $PSScriptRoot 'icon0.png'),[Drawing.Imaging.ImageFormat]::Png)
$paint.Dispose()
$font.Dispose()
$g.Dispose()
$img.Dispose()
