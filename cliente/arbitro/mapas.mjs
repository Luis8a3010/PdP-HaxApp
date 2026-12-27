// Mapas de referencia: lo que entiende node-haxball de un .hbs.
//   node cliente/arbitro/mapas.mjs <cuántos> [semilla]   mapas al azar; una línea con el .hbs y otra con sus bytes
//   node cliente/arbitro/mapas.mjs --leer <a.hbs>...     los bytes de cada archivo, uno por línea
import { readFileSync } from 'node:fs'
import { createHaxball } from './haxball.mjs'
import { customStadium } from './mapa.mjs'

const { api } = createHaxball()
/** Los bytes con los que el mapa viaja a los jugadores. Los nombres de una letra son de node-haxball. */
function bytes(text) {
  const stadium = api.Utils.parseStadium(text)
  if (!stadium) throw new Error(`node-haxball no entiende ${text.slice(0, 200)}`)
  const writer = api.Impl.Stream.Writer.create()
  stadium.l(writer)
  return Buffer.from(writer.toUint8Array()).toString('hex')
}

if (process.argv[2] === '--leer') {
  for (const file of process.argv.slice(3)) console.log(bytes(readFileSync(file, 'utf8')))
  process.exit()
}

let seed = Number(process.argv[3] ?? 1)
function random() {
  seed = seed + 0x6d2b79f5 | 0
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
  t = t + Math.imul(t ^ (t >>> 7), 61 | t) ^ t
  return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32
}
const pick = (...options) => options[Math.floor(random() * options.length)]
const int = (limit) => Math.floor(random() * limit)
const number = () => pick(int(500) - 250, random() * 600 - 300, random(), 0, -0, 1e-9)
const point = () => [number(), number()]
const color = () => pick('transparent', 'FFffFF', '00ff0', 'zz', '12g4', [1, 2, 3], [255, 128, 0.7])
const groups = () => Array.from({ length: int(4) }, () => pick('all', 'ball', 'red', 'blue', 'redKO', 'blueKO', 'wall', 'kick', 'score', 'c0', 'c1', 'c2', 'c3', 'otro'))
const many = (max, make) => Array.from({ length: int(max + 1) }, make)

/** Cada campo falta a menudo; a veces está vacío. */
function maybe(fields) {
  const object = {}
  for (const [name, make] of Object.entries(fields)) if (random() < 0.4) object[name] = random() < 0.1 ? null : make()
  return object
}
const collision = { bCoef: number, cMask: groups, cGroup: groups }
const disc = { pos: point, speed: point, gravity: point, radius: () => random() * 30, invMass: random, damping: random, color, ...collision }

function stadium() {
  const trait = () => random() < 0.3 ? { trait: pick('a', 'b', 'no existe') } : {}
  const vertexes = [...many(6, () => ({ x: number(), y: number(), ...maybe(collision), ...trait() })), { x: 1, y: 2 }]
  const discs = [...many(5, () => ({ ...maybe(disc), ...trait() })), {}]
  const ballPhysics = pick(undefined, null, 'disc0', {}, maybe(disc))
  const total = discs.length + (ballPhysics === 'disc0' ? 0 : 1)
  return {
    name: pick('Mapa ñ 🙂', '', "a'b\"c\\d"), width: number(), height: number(), ballPhysics, vertexes, discs,
    ...maybe({
      spawnDistance: number, maxViewWidth: () => int(2000), cameraFollow: () => pick('player', 'ball', ''),
      kickOffReset: () => pick('full', 'partial'), canBeStored: () => pick(true, false),
      playerPhysics: () => maybe({ gravity: point, radius: random, bCoef: number, invMass: number, damping: number, cGroup: groups, acceleration: number, kickingAcceleration: number, kickingDamping: number, kickStrength: number, kickback: number }),
      redSpawnPoints: () => many(3, point), blueSpawnPoints: () => many(3, point)
    }),
    traits: { a: maybe({ ...disc, vis: () => false, bias: number, curve: () => int(360) }), b: maybe(collision) },
    bg: maybe({ type: () => pick('grass', 'hockey', 'none', 'x'), width: number, height: number, kickOffRadius: () => int(90), cornerRadius: () => int(90), goalLine: number, color }),
    segments: many(6, () => ({ v0: int(vertexes.length), v1: int(vertexes.length), ...maybe({ bias: number, curve: () => pick(int(720) - 360, 10, 9.99, 340, -10, random() * 360), curveF: number, vis: () => pick(true, false), color, ...collision }), ...trait() })),
    planes: many(4, () => ({ normal: pick(point(), [0, 1], [3, 4]), dist: number(), ...maybe(collision), ...trait() })),
    goals: many(3, () => ({ p0: point(), p1: point(), team: pick('red', 'blue') })),
    joints: many(4, () => ({ d0: int(total), d1: int(total), ...maybe({ length: () => pick(number(), point()), strength: () => pick('rigid', random()), color }) }))
  }
}

for (const text of [customStadium('full'), customStadium('partial')]) console.log(`${text}\n${bytes(text)}`)
for (let i = Number(process.argv[2]); i > 0; i--) {
  const text = JSON.stringify(stadium())
  console.log(`${text}\n${bytes(text)}`)
}
