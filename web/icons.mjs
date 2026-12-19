// Render each native size from vectors. The menu bar has a separate optical cut.
import { Resvg } from '@resvg/resvg-js'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import * as lucide from 'lucide-react'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'

const dest = new URL('./dist-native/', import.meta.url)
mkdirSync(dest, { recursive: true })
const write = (name, data) => writeFileSync(new URL(name, dest), data)
const pointer = readFileSync(new URL('./public/cursor.svg', import.meta.url), 'utf8')
const status = readFileSync(new URL('./art/status.svg', import.meta.url), 'utf8')
const wallpaper = readFileSync(new URL('./art/wallpaper.svg', import.meta.url), 'utf8')
const contents = (svg) => svg.slice(svg.indexOf('>') + 1, svg.lastIndexOf('</svg>'))
// Keep a clear white tile. The larger menu bar silhouette stays legible at 16px.
const badge = (size, mac = false) => {
  const inset = mac ? '-10 -10 120 120' : '0 0 100 100'
  const mark =
    size <= 24
      ? `<g transform="translate(5 5) scale(2.5)" fill="#1959eb">${contents(status)}</g>`
      : contents(pointer)
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${inset}">
    <rect x="2" y="2" width="96" height="96" rx="22" fill="#fff"/>
    ${mark}
  </svg>`
}
const draw = (svg, value) => new Resvg(svg, { fitTo: { mode: 'width', value } }).render()
const tile = (size, mac) => draw(badge(size, mac), size)
write('status.rgba', draw(status, 36).pixels)
write('brand.rgba', draw(pointer, 128).pixels)
write('tray.rgba', tile(32).pixels)
write('omniarrow.png', tile(256).asPng())

const sizes = [16, 24, 32, 48, 64, 128, 256]
const header = Buffer.alloc(6 + sizes.length * 16)
header.writeUInt16LE(1, 2)
header.writeUInt16LE(sizes.length, 4)
let offset = header.length
const images = sizes.map((size, i) => {
  const png = tile(size).asPng()
  const entry = 6 + 16 * i
  header[entry] = header[entry + 1] = size % 256
  header.writeUInt16LE(1, entry + 4)
  header.writeUInt16LE(32, entry + 6)
  header.writeUInt32LE(png.length, entry + 8)
  header.writeUInt32LE(offset, entry + 12)
  offset += png.length
  return png
})
write('omniarrow.ico', Buffer.concat([header, ...images]))

function chunk(id, data) {
  const info = Buffer.alloc(8)
  info.write(id, 0, 'ascii')
  info.writeUInt32BE(8 + data.length, 4)
  return Buffer.concat([info, data])
}
const types = {
  icp4: 16,
  icp5: 32,
  icp6: 64,
  ic07: 128,
  ic08: 256,
  ic09: 512,
  ic10: 1024,
  ic11: 32,
  ic12: 64,
  ic13: 256,
  ic14: 512,
}
const icons = Object.entries(types).map(([id, size]) => chunk(id, tile(size, true).asPng()))
write('omniarrow.icns', chunk('icns', Buffer.concat(icons)))

// A single monochrome atlas for the Rust desktop renderer. The order is
// shared with src/desktop/paint.rs and does not depend on package exports.
const symbols =
  'Plus Settings2 Play Link2 Mouse Keyboard LockKeyhole Unlink ChevronDown X Monitor Laptop MousePointer2 MousePointerClick ArrowLeftRight Check CircleStop Pin CornerUpLeft Copy RefreshCw Network ShieldCheck Trash2 Moon Wallpaper Power Minus ArrowUp ArrowRight ArrowDown ArrowLeft CircleHelp CheckCheck Wifi Pencil ChevronRight Info Undo2 Dot Grip Ellipsis LayoutGrid TriangleAlert Plug LogOut Cable ArrowDownToLine'.split(
    ' ',
  )
const atlas = Buffer.alloc(64 * 64 * symbols.length * 4)
symbols.forEach((name, i) => {
  // A landscape without a display stand keeps still artwork distinct from live video.
  const svg =
    name === 'Wallpaper'
      ? wallpaper
      : renderToStaticMarkup(
          createElement(lucide[name], { color: '#fff', size: 64, strokeWidth: 1.8 }),
        )
  const pixels = draw(svg, 64).pixels
  for (let y = 0; y < 64; y++) {
    const offset = ((Math.floor(i / 8) * 64 + y) * 512 + (i % 8) * 64) * 4
    Buffer.from(pixels.buffer, pixels.byteOffset + y * 256, 256).copy(atlas, offset)
  }
})
write('symbols.rgba', atlas)
