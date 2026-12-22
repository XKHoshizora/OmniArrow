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
const finder = readFileSync(new URL('./art/cursor-mac-16.svg', import.meta.url), 'utf8')
const small = readFileSync(new URL('./art/cursor-small.svg', import.meta.url), 'utf8')
const status = readFileSync(new URL('./art/status.svg', import.meta.url), 'utf8')
const wallpaper = readFileSync(new URL('./art/wallpaper.svg', import.meta.url), 'utf8')
const contents = (svg) => svg.slice(svg.indexOf('>') + 1, svg.lastIndexOf('</svg>'))
// The small app icon has its own pixel-aligned dots. Only the monochrome
// macOS menu bar uses the plain arrow.
const badge = (size, mac = false) => {
  // At 16px the Mac tile's additional inset pushes the middle dot between
  // pixels. Anchor the three centers to the Finder grid instead.
  if (mac && size === 16) {
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">
      <rect x="1.6" y="1.6" width="12.8" height="12.8" rx="2.93" fill="#fff"/>
      ${contents(finder)}
    </svg>`
  }
  const inset = mac ? '-10 -10 120 120' : '0 0 100 100'
  const mark = size <= 32 ? `<g transform="scale(6.25)">${contents(small)}</g>` : contents(pointer)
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

const sizes = [16, 20, 24, 28, 32, 40, 48, 64, 128, 256]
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

// Microsoft's resource compiler accepts PNG in ICON resources but rejects
// PNG frames in CURSOR resources. Emit a bottom-up 32-bit DIB and its
// DWORD-aligned, one-bit AND mask so rc.exe and windres use the same frames.
function cursorDib(svg, size) {
  const pixels = draw(svg, size).pixels
  const stride = Math.ceil(size / 32) * 4
  const mask = 40 + size * size * 4
  const dib = Buffer.alloc(mask + stride * size)
  dib.writeUInt32LE(40, 0)
  dib.writeInt32LE(size, 4)
  dib.writeInt32LE(size * 2, 8) // Combined height of the color and mask planes.
  dib.writeUInt16LE(1, 12)
  dib.writeUInt16LE(32, 14)
  dib.writeUInt32LE(size * size * 4, 20)
  for (let row = 0; row < size; row++) {
    for (let x = 0; x < size; x++) {
      const src = ((size - 1 - row) * size + x) * 4
      const dst = 40 + (row * size + x) * 4
      const a = pixels[src + 3]
      if (a === 0) {
        dib[mask + row * stride + (x >> 3)] |= 0x80 >> (x & 7)
        continue
      }
      // Resvg returns premultiplied RGBA. A cursor file stores straight BGRA.
      for (let c = 0; c < 3; c++) dib[dst + c] = Math.round((pixels[src + 2 - c] * 255) / a)
      dib[dst + 3] = a
    }
  }
  return dib
}

// The same 24-pixel artwork and hotspots as the browser. Each cursor has
// a transparent gutter to fit the Windows 32-pixel system cursor box.
for (const [name, x, y] of [
  ['arrow', 2, 2],
  ['point', 9, 2],
  ['hold', 12, 12],
  ['blocked', 12, 12],
]) {
  const svg = readFileSync(new URL(`./public/pointers/${name}.svg`, import.meta.url), 'utf8')
  const padded = svg.replace('viewBox="0 0 24 24"', 'viewBox="0 0 32 32"')
  const sizes = [32, 40, 48, 56, 64, 72, 80, 96, 112, 128]
  const directory = Buffer.alloc(6 + sizes.length * 16)
  directory.writeUInt16LE(2, 2)
  directory.writeUInt16LE(sizes.length, 4)
  let offset = directory.length
  const frames = sizes.map((size, i) => {
    const frame = cursorDib(padded, size)
    const entry = 6 + 16 * i
    directory[entry] = directory[entry + 1] = size
    directory.writeUInt16LE(Math.round((x * size) / 32), entry + 4)
    directory.writeUInt16LE(Math.round((y * size) / 32), entry + 6)
    directory.writeUInt32LE(frame.length, entry + 8)
    directory.writeUInt32LE(offset, entry + 12)
    offset += frame.length
    return frame
  })
  write(`canvas-${name}.cur`, Buffer.concat([directory, ...frames]))
}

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
  'Plus Settings2 Play Link2 Mouse Keyboard LockKeyhole Unlink ChevronDown X Monitor Laptop MousePointer2 MousePointerClick ArrowLeftRight Check CircleStop Pin CornerUpLeft Copy RefreshCw Network ShieldCheck Trash2 Moon Wallpaper Power Minus ArrowUp ArrowRight ArrowDown ArrowLeft CircleHelp CheckCheck Wifi Pencil ChevronRight Info Undo2 Dot Grip Ellipsis LayoutGrid TriangleAlert Plug LogOut Cable ArrowDownToLine Scan Redo2 Pause Move LocateFixed BookOpen Languages Activity AppWindow Repeat2 PanelsTopLeft CalendarCheck'.split(
    ' ',
  )
const atlas = Buffer.alloc(64 * 64 * Math.ceil(symbols.length / 8) * 8 * 4)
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
