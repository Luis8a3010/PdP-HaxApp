// Una sala de verdad, con node-haxball de anfitrión, sin salir de este PC:
//   node cliente/arbitro/sala.mjs [--clave x] [--mapa n|archivo.hbs] [--retraso ms] [--perdida 0..1] [--bots n] [--captcha] [--agitada carpeta [--trucos a,b]] [--cortes ms] [--saltos ms] [--goles ms] [--dorsales]
// Hace también de servidor de conexión. Con --retraso o --perdida, los paquetes pasan por un
// intermediario que los atrasa y descarta. Con --captcha la sala pide un permiso, que da una
// página local con la misma forma que la de HaxBall. Con --agitada pasa de todo a la vez, como en las
// salas llevadas por un bot: gente que entra y sale, cambios de discos, camisetas, avatares, tiros y
// los mapas .hbs de esa carpeta. Escribe un objeto JSON por línea: primero el puerto
// y la sala, y después lo que ve el anfitrión.
import { readFileSync, readdirSync } from 'node:fs'
import { createRequire } from 'node:module'
import { join } from 'node:path'
import { parseArgs } from 'node:util'
import { customStadium } from './mapa.mjs'
import { ROOM, say, startServer } from './servidor.mjs'

const require = createRequire(import.meta.url)

const { values: options } = parseArgs({
  options: {
    clave: { type: 'string' }, mapa: { type: 'string', default: '0' }, retraso: { type: 'string', default: '0' },
    perdida: { type: 'string', default: '0' }, cortes: { type: 'string', default: '0' }, saltos: { type: 'string', default: '0' }, puerto: { type: 'string', default: '0' }, bots: { type: 'string', default: '3' },
    captcha: { type: 'boolean' }, agitada: { type: 'string' }, trucos: { type: 'string' }, goles: { type: 'string', default: '0' },
    dorsales: { type: 'boolean' }
  }
})
// --- Anfitrión.
const { port } = await startServer(options)
const { Room, Utils } = require('node-haxball')(undefined, {
  backend: { hostname: `127.0.0.1:${port}`, hostnameWs: `127.0.0.1:${port}`, secure: false }
})
const stadium = options.mapa.endsWith('.hbs')
  ? Utils.parseStadium(readFileSync(options.mapa, 'utf8'))
  : options.mapa === 'propio' ? Utils.parseStadium(customStadium('full')) : Utils.getDefaultStadiums()[Number(options.mapa)]

Room.create({ name: 'Sala local ñ', password: options.clave ?? null, showInRoomList: false, noPlayer: true, maxPlayerCount: 30, token: 'local', geo: { lat: 0, lon: 0, flag: 'co' } }, {
  storage: { player_name: 'anfitrión', avatar: null },
  onOpen: (room) => {
    room.onPlayerJoin = (player) => {
      say({ entra: player.name, id: player.id, auth: room.players.find((p) => p.id === player.id)?.auth ?? null })
      room.setPlayerTeam(player.id, 1)
    }
    room.onPlayerLeave = (player) => say({ sale: player.name })
    room.onPlayerSyncChange = (id, desynced) => say({ desincronizado: desynced, id })
    room.onPlayerChat = (id, message) => {
      say({ chat: message, id })
      if (message === '!fuera') room.kickPlayer(id, 'prueba', false)
      if (message === '!eco') room.sendAnnouncement('eco ñ 🙂', id, 0x00ff00, 1, 1)
    }
    room.onPlayerInputChange = (id, input) => { if (id < 100) say({ tecla: input, id }) }
    room.onError = (error) => say({ error: String(error) })
    room.onRoomLink = () => say({ puerto: port, sala: ROOM })
    room.setCurrentStadium(stadium)
    room.setScoreLimit(3)
    room.setTimeLimit(3)
    const bots = Array.from({ length: Number(options.bots) }, (_, i) => 100 + i)
    for (const id of bots) {
      room.fakePlayerJoin(id, `bot ${id}`, 'es', '🙂', 'x', 'x')
      room.setPlayerTeam(id, 1 + (id % 2))
    }
    // Con --dorsales, camisetas a rayas y cada bot con su número.
    if (options.dorsales) {
      room.setTeamColors(1, 0, 0xffffff, 0xb0202a, 0x18326e, 0xb0202a)
      room.setTeamColors(2, 60, 0x1c2a50, 0xf4f4f4, 0x9ec7ee)
      for (const id of bots) room.fakeSetPlayerAvatar(String((id * 7) % 23 + 1), id)
    }
    room.startGame()
    // Los bots persiguen la pelota, para que haya toques y goles.
    setInterval(() => {
      const state = room.gameState
      if (!state) return room.startGame()
      const ball = state.physicsState.discs[0].pos
      for (const player of room.players) {
        if (!bots.includes(player.id) || !player.disc || Math.random() < 0.6) continue
        const { x, y } = player.disc.pos
        const behind = player.team.id === 1 ? -10 : 10
        const input = (ball.x + behind > x + 2 ? 8 : ball.x + behind < x - 2 ? 4 : 0) | (ball.y > y + 2 ? 2 : ball.y < y - 2 ? 1 : 0) | (Math.random() < 0.5 ? 16 : 0)
        room.fakeSendPlayerInput(input, player.id)
      }
    }, 100)
    // Con --goles, cada tanto un bot tira desde lejos a la portería vacía.
    if (Number(options.goles)) {
      setInterval(() => {
        if (room.gameState?.state === 1) room.setDiscProperties(0, { x: 200, y: -45, xspeed: 9, yspeed: 0.3 })
      }, Number(options.goles))
    }
    if (options.agitada) shake(room, bots, options.agitada, options.trucos?.split(','))
  },
  onClose: (error) => say({ cerrada: String(error) })
})

/** Una sala en la que no para de pasar de todo. */
function shake(room, bots, folder, wanted) {
  const maps = readdirSync(folder).filter((name) => name.endsWith('.hbs')).flatMap((name) => {
    try { return [Utils.parseStadium(readFileSync(join(folder, name), 'utf8'))] } catch { return [] }
  })
  const pick = (list) => list[Math.floor(Math.random() * list.length)]
  const some = (from, to) => from + Math.random() * (to - from)
  const whole = (from, to) => Math.floor(some(from, to + 1))
  const names = ['🐢 ñ', '⚽'.repeat(12) + 'x', 'ㅤ', '𝓛𝓾𝓲𝓼', 'a'.repeat(25), '👨‍👩‍👧‍👦👨‍👩‍👧‍👦👨‍👩‍👧', '']
  let next = 200
  const someone = () => pick(room.players)?.id ?? 0
  const change = () => {
    const all = {
      x: some(-300, 300), y: some(-150, 150), xspeed: some(-8, 8), yspeed: some(-8, 8), xgravity: some(-0.05, 0.05), ygravity: some(-0.05, 0.05),
      radius: some(4, 30), bCoeff: some(0, 1.5), invMass: some(0, 2), damping: some(0.9, 1), color: whole(-1, 0xffffff), cMask: whole(0, 63), cGroup: whole(0, 255)
    }
    return Object.fromEntries(Object.entries(all).filter(() => Math.random() < 0.3))
  }
  const tricks = {
    entra: () => { if (room.players.length < 26) { bots.push(++next); room.fakePlayerJoin(next, pick(names), pick(['es', 'EC', '']), pick([null, '🙂', '10']), 'x', 'x'); room.setPlayerTeam(next, whole(0, 2)) } },
    sale: () => { if (bots.length > 8) room.fakePlayerLeave(bots.splice(whole(0, bots.length - 1), 1)[0]) },
    expulsa: () => { if (bots.length > 8) { const [id] = bots.splice(whole(0, bots.length - 1), 1); room.kickPlayer(id, 'x', false) } },
    equipo: () => room.setPlayerTeam(someone(), whole(0, 2)),
    disco: () => { if (room.gameState) room.setDiscProperties(whole(0, room.gameState.physicsState.discs.length - 1), change()) },
    jugador: () => { if (room.gameState) room.setPlayerDiscProperties(someone(), change()) },
    pelota: () => { if (room.gameState) room.setDiscProperties(0, { x: 0, y: 0, xspeed: 0, yspeed: -0, radius: some(5, 10), color: whole(0, 0xffffff) }) },
    avatar: () => room.setPlayerAvatar(someone(), pick([null, '🙂', '1']), true),
    suyo: () => room.fakeSetPlayerAvatar(pick(['', '🙂', 'xy']), pick(bots)),
    camiseta: () => room.setTeamColors(whole(1, 2), whole(0, 255), whole(0, 0xffffff), ...Array.from({ length: whole(1, 3) }, () => whole(0, 0xffffff))),
    tiros: () => room.setKickRateLimit(whole(-1, 20), whole(-1, 40), whole(-1, 12)),
    orden: () => room.reorderPlayers([someone(), someone(), someone()], Math.random() < 0.5),
    admin: () => room.setPlayerAdmin(someone(), Math.random() < 0.5),
    cierra: () => room.lockTeams(),
    reparte: () => room.autoTeams(),
    pausa: () => { room.pauseGame(); setTimeout(() => room.pauseGame(), 300) },
    aviso: () => room.sendAnnouncement('ñ 🙂 '.repeat(whole(1, 180)), pick([null, someone()]), whole(-1, 0xffffff), whole(0, 5), whole(0, 2)),
    escribe: () => room.fakeSetPlayerChatIndicator(Math.random() < 0.5, pick(bots)),
    habla: () => room.fakeSendPlayerChat(pick(names) + ' hola', pick(bots))
  }
  const often = wanted ?? [...Object.keys(tricks), 'mapa']
  setInterval(() => {
    const trick = pick(often)
    try { tricks[trick]?.() } catch (error) { say({ truco: trick, error: String(error) }) }
  }, 40)
  setInterval(() => {
    room.stopGame()
    const map = often.includes('mapa') ? pick(maps) : null
    if (map) room.setCurrentStadium(map)
    room.setScoreLimit(whole(0, 5))
    room.setTimeLimit(whole(0, 3))
    room.startGame()
    say({ mapa: map?.name, discos: map?.discs.length })
  }, 9000)
}
