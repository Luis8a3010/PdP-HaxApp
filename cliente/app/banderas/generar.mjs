// Junta las banderas de flag-icons (MIT) en una sola imagen pequeña. Solo hace falta si cambian:
//   npm pack flag-icons && tar -xzf flag-icons-*.tgz && npm i @resvg/resvg-js
//   node generar.mjs CARPETA_4x3
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { crc32, deflateSync } from 'node:zlib'

const { Resvg } = createRequire(join(process.cwd(), 'x.js'))('@resvg/resvg-js')
const [WIDTH, HEIGHT, COLUMNS, FINE] = [40, 30, 16, 4]
const folder = process.argv[2]
// HaxBall manda dos letras: las regiones, como gb-eng, no salen nunca.
const codes = readdirSync(folder).map((f) => f.replace('.svg', '')).filter((c) => /^[a-z]{2}$/.test(c)).sort()
const rows = Math.ceil(codes.length / COLUMNS)
const [width, height] = [WIDTH * COLUMNS, HEIGHT * rows]
const all = Buffer.alloc(width * height * 3)
codes.forEach((code, i) => {
  const flag = new Resvg(readFileSync(join(folder, `${code}.svg`), 'utf8'), { fitTo: { mode: 'width', value: WIDTH * FINE } })
  const { pixels } = flag.render()
  const [left, top] = [(i % COLUMNS) * WIDTH, Math.floor(i / COLUMNS) * HEIGHT]
  for (let y = 0; y < HEIGHT; y++)
    for (let x = 0; x < WIDTH; x++)
      for (let c = 0; c < 3; c++) {
        let sum = 0
        for (let j = 0; j < FINE * FINE; j++)
          sum += pixels[((y * FINE + (j >> 2)) * WIDTH * FINE + x * FINE + (j & 3)) * 4 + c]
        all[((top + y) * width + left + x) * 3 + c] = Math.round(sum / FINE / FINE)
      }
})
const chunk = (name, data) => {
  const body = Buffer.concat([Buffer.from(name), data])
  const [size, sum] = [Buffer.alloc(4), Buffer.alloc(4)]
  size.writeUInt32BE(data.length)
  sum.writeUInt32BE(crc32(body))
  return Buffer.concat([size, body, sum])
}
const head = Buffer.alloc(13)
head.writeUInt32BE(width)
head.writeUInt32BE(height, 4)
head.set([8, 2, 0, 0, 0], 8)
// Cada fila guarda lo que cambia respecto a la de arriba, que ocupa menos.
const lines = Buffer.concat(
  Array.from({ length: height }, (_, y) => {
    const line = Buffer.alloc(1 + width * 3, 2)
    for (let i = 0; i < width * 3; i++) line[1 + i] = all[y * width * 3 + i] - (y ? all[(y - 1) * width * 3 + i] : 0)
    return line
  }),
)
const parts = [chunk('IHDR', head), chunk('IDAT', deflateSync(lines, { level: 9 })), chunk('IEND', Buffer.alloc(0))]
const signature = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
writeFileSync(new URL('banderas.png', import.meta.url), Buffer.concat([signature, ...parts]))
writeFileSync(new URL('codigos.txt', import.meta.url), codes.join(''))
console.log(`${codes.length} banderas, ${width}x${height}`)
