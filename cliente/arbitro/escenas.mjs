// Genera partidas inventadas, sin datos de nadie, para las pruebas del repositorio:
//   node cliente/arbitro/escenas.mjs cliente/pruebas
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createHaxball } from './haxball.mjs'
import { customStadium } from './mapa.mjs'

const FRAMES = 60 * 40
const out = process.argv[2]

/** Azar repetible, para que las escenas no cambien al regenerarlas. */
function randomizer(seed) {
  return () => {
    seed = seed + 0x6d2b79f5 | 0
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
    t = t + Math.imul(t ^ (t >>> 7), 61 | t) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32
  }
}

function record(name, getStadium, seed) {
  const { api, advance } = createHaxball()
  const random = randomizer(seed)
  const pick = (list) => list[Math.floor(random() * list.length)]
  const room = api.Room.sandbox({}, { controlledPlayerId: 0 })
  room.playerJoin(1, 'uno', 'co', '🙂', 'x', 'x')
  room.playerJoin(2, 'dos ñ', 'ar', null, 'x', 'x')
  room.setPlayerAdmin(1, true, 0)
  const stadium = getStadium(api)
  room.setCurrentStadium(stadium, 0)
  room.setScoreLimit(3, 0)
  room.setTimeLimit(1, 0)
  room.setPlayerTeam(1, 1, 0)
  room.setPlayerTeam(2, 2, 0)
  room.startRecording()
  room.startGame(0)

  let nextId = 3
  for (let frame = 0; frame < FRAMES; frame++) {
    const state = room.state
    const ids = state.players.map((p) => p.id)
    const game = state.gameState
    for (const p of state.players) {
      if (random() > 0.12) continue
      // Suele ir hacia la pelota, para que haya toques, tiros y goles.
      const ball = game?.physicsState.discs[0].pos
      let input = Math.floor(random() * 32)
      if (p.disc && ball && random() < 0.8) {
        const { x, y } = p.disc.pos
        const goal = p.team.id === 1 ? 12 : -12
        input = (ball.x - goal > x + 2 ? 8 : ball.x - goal < x - 2 ? 4 : 0) | (ball.y > y + 2 ? 2 : ball.y < y - 2 ? 1 : 0) | (random() < 0.5 ? 16 : 0)
      }
      room.playerInput(input, p.id)
    }
    const by = pick([0, 0, 1, 2])
    if (random() < 0.02) {
      const actions = [
        () => { if (ids.length < 8) { room.playerJoin(nextId, `j${nextId}`, 'es', 'ab', 'x', 'x'); room.setPlayerTeam(nextId++, pick([1, 2]), 0) } },
        () => room.setPlayerTeam(pick(ids), pick([0, 1, 2]), by),
        () => room.setPlayerTeam(pick(ids), pick([1, 2]), 0),
        () => { if (ids.length > 3) room.kickPlayer(pick(ids), 'fuera', false, by) },
        () => room.setGamePaused(true, by),
        () => room.setGamePaused(false, 0),
        () => room.autoTeams(by),
        () => room.reorderPlayers([pick(ids), pick(ids)], random() < 0.5, 0),
        () => room.setKickRateLimit(pick([0, 2, 10]), pick([0, 15]), pick([0, 3]), by),
        () => room.setDiscProperties(0, 0, { x: random() * 200 - 100, y: random() * 100, xspeed: random() * 8 - 4, ygravity: random() * 0.02 }, 0),
        () => { const side = pick([-1, 1]); room.setDiscProperties(0, 0, { x: side * 300, y: 0, xspeed: side * 15, yspeed: random() }, 0) },
        () => room.setDiscProperties(pick(ids), 1, { radius: 10 + random() * 10, invMass: random(), cMask: 63, color: 0xff00ff }, 0),
        () => room.setTeamsLock(random() < 0.5, by),
        () => room.setTeamColors(pick([1, 2]), 60, [0xffffff, 0x112233, 0x445566], by),
        () => room.setPlayerAdmin(pick(ids), random() < 0.5, by),
        () => room.setPlayerAvatar('xyz', pick(ids), false),
        () => room.setPlayerAvatar('zz', pick(ids), true),
        () => room.setPlayerSync(random() < 0.5, pick(ids)),
        () => room.sendAnnouncement('aviso', 0xffffff, 0, 1, null, 0),
        () => room.playerChat('hola 🙂', pick(ids)),
        () => room.setPlayerChatIndicator(1, pick(ids)),
        () => room.setScoreLimit(9, 0),
        () => room.sendPingData((_, i) => 40 + i, 0),
        () => room.sendCustomEvent(7, { hola: 'ñ' }, by),
        () => room.sendBinaryCustomEvent(7, new Uint8Array([1, 2, 3]), by),
        () => room.setPlayerIdentity(pick(ids), { a: 1 }, 0),
        () => { if (random() < 0.3) { room.stopGame(0); room.setScoreLimit(pick([0, 2]), 0); room.setCurrentStadium(stadium, by) } }
      ]
      pick(actions)()
    }
    if (!room.state.gameState && random() < 0.1) room.startGame(0)
    // Un tablero que se vacía deja de probar nada.
    if (room.state.gameState?.pauseGameTickCounter === 120 && random() < 0.05) room.setGamePaused(false, 0)
    const now = room.currentFrameNo
    while (room.currentFrameNo === now) advance(8)
  }
  writeFileSync(join(out, `${name}.hbr2`), room.stopRecording())
}

const builtin = createHaxball().api.Utils.getDefaultStadiums()
builtin.forEach((stadium, i) => {
  record(`mapa-${i}`, (api) => api.Utils.getDefaultStadiums()[i], 100 + i)
})
for (const [i, reset] of ['partial', 'full', 'full'].entries()) {
  record(`propio-${i}`, (api) => api.Utils.parseStadium(customStadium(reset)), 200 + i)
}
