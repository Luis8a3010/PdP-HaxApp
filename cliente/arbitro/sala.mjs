// Una sala de verdad, con node-haxball de anfitrión, sin salir de este PC:
//   node cliente/arbitro/sala.mjs [--clave x] [--mapa n] [--retraso ms] [--perdida 0..1] [--bots n] [--captcha]
// Hace también de servidor de conexión. Con --retraso o --perdida, los paquetes pasan por un
// intermediario que los atrasa y descarta. Con --captcha la sala pide un permiso, que da una
// página local con la misma forma que la de HaxBall. Escribe un objeto JSON por línea: primero el puerto
// y la sala, y después lo que ve el anfitrión.
import { createRequire } from 'node:module'
import { parseArgs } from 'node:util'
import { customStadium } from './mapa.mjs'
import { ROOM, say, startServer } from './servidor.mjs'

const require = createRequire(import.meta.url)

const { values: options } = parseArgs({
  options: {
    clave: { type: 'string' }, mapa: { type: 'string', default: '0' }, retraso: { type: 'string', default: '0' },
    perdida: { type: 'string', default: '0' }, puerto: { type: 'string', default: '0' }, bots: { type: 'string', default: '3' },
    captcha: { type: 'boolean' }
  }
})
// --- Anfitrión.
const { port } = await startServer(options)
const { Room, Utils } = require('node-haxball')(undefined, {
  backend: { hostname: `127.0.0.1:${port}`, hostnameWs: `127.0.0.1:${port}`, secure: false }
})
const stadium = options.mapa === 'propio' ? Utils.parseStadium(customStadium('full')) : Utils.getDefaultStadiums()[Number(options.mapa)]

Room.create({ name: 'Sala local ñ', password: options.clave ?? null, showInRoomList: false, noPlayer: true, maxPlayerCount: 12, token: 'local', geo: { lat: 0, lon: 0, flag: 'co' } }, {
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
  },
  onClose: (error) => say({ cerrada: String(error) })
})
