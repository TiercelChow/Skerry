# Skerry 图标

当前采用 `skerry-icon-reef-natural.png`：自然深灰色、有棱角的礁石，配青绿色水纹与暖白底。应用、官网及添加到主屏幕时均使用这一版。

主稿尺寸：1254 × 1254。主稿 SHA-256：`1a29787d473d77dac2ce3e1ddc8038b9c9075965b3376fe40d381e5f73d3d884`。

生产资源位于 `frontend/public/` 与 `website/public/`，两处内容相同：

- `skerry-icon-32.png`、`skerry-icon-64.png`：浏览器及导航。
- `skerry-icon-180.png`：Apple 主屏幕图标。
- `skerry-icon-192.png`、`skerry-icon-512.png`：Web App 图标及较大展示。
- `favicon.ico`：包含 32 与 64 像素的 PNG 图层，兼容默认 favicon 请求。
- `site.webmanifest`：Skerry 的安装名称与图标入口。

PNG 资源仅对主稿进行等比尺寸转换，无重新绘制或改色。其他概念图保留为设计探索记录。
