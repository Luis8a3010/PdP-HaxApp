// Escribe la huella de cada replay según node-haxball:
//   node cliente/arbitro/huellas.mjs <carpeta de salida> <replay.hbr2>...
// Formato, en enteros de 32 bits: número de fotogramas y sus huellas; número de
// sumas de control y pares (fotograma, suma); número de goles y pares (fotograma, equipo).
import { readFileSync, writeFileSync } from 'node:fs'
import { basename, join } from 'node:path'
import { createHaxball } from './haxball.mjs'

const CHECKSUM_EVERY = 600

const float = new Float64Array(1)
const words = new Uint32Array(float.buffer)
let hash = 0
function int(value) {
  hash = Math.imul(hash ^ value, 16777619)
  hash ^= hash >>> 15
}
function double(value) {
  float[0] = value
  if (value !== value) { int(0); int(0x7ff80000); return }
  int(words[0]); int(words[1])
}

function fingerprint(state) {
  hash = 2166136261 | 0
  const game = state.gameState
  for (const value of [state.scoreLimit, state.timeLimit, state.kickRate_min, state.kickRate_rate, state.kickRate_max, +state.teamsLocked]) int(value)
  int(game ? 1 : 0)
  if (game) {
    int(game.physicsState.discs.length)
    for (const d of game.physicsState.discs) {
      for (const { x, y } of [d.pos, d.speed, d.gravity]) { double(x); double(y) }
      for (const value of [d.radius, d.bCoef, d.invMass, d.damping]) double(value)
      int(d.color); int(d.cMask); int(d.cGroup)
    }
    for (const value of [game.goalTickCounter, game.state, game.redScore, game.blueScore, game.pauseGameTickCounter, game.goalConcedingTeam.id]) int(value)
    double(game.timeElapsed)
  }
  int(state.players.length)
  for (const p of state.players) {
    int(p.id); int(p.team.id); int(p.avatarNumber); int(p.input)
    int(+p.isKicking); int(p.kickRateMaxTickCounter); int(p.kickRateMinTickCounter); int(+p.isAdmin)
    int(p.disc ? game.physicsState.discs.indexOf(p.disc) : -1)
  }
  return hash
}

function trace(bytes) {
  const { api, advance } = createHaxball()
  const frames = []
  const checksums = []
  const goals = []
  const reader = api.Replay.read(bytes, { onTeamGoal: (team) => goals.push(reader.getCurrentFrameNo(), team) })
  let ended = false
  reader.onEnd = () => { ended = true }
  reader.setSpeed(1)
  let last = -1
  // Medio fotograma cada vez, para no saltarse ninguno al redondear.
  while (!ended) {
    advance(8)
    const frame = reader.getCurrentFrameNo()
    if (frame === last) continue
    if (frame > last + 1 && last >= 0) throw new Error(`Se saltó del ${last} al ${frame}`)
    last = frame
    if (frame === 0) continue
    frames.push(fingerprint(reader.state))
    // `r1` es la suma de control del protocolo; node-haxball no le da otro nombre.
    if (frame === 1 || frame % CHECKSUM_EVERY === 0) checksums.push(frame, reader.state.r1())
  }
  reader.destroy()
  return Int32Array.from([frames.length, ...frames, checksums.length / 2, ...checksums, goals.length / 2, ...goals])
}

const [out, ...files] = process.argv.slice(2)
for (const file of files) {
  const result = trace(new Uint8Array(readFileSync(file)))
  writeFileSync(join(out, basename(file).replace(/\.hbr2$/, '.huella')), result)
}
