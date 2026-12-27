// Jugadores de node-haxball que entran en una sala creada con la app:
//   node cliente/arbitro/jugadores.mjs <puerto> [--cuantos n] [--clave x] [--trampa]
// Persiguen la pelota. Con --trampa, el primero mueve la suya a escondidas, para comprobar
// que la sala se da cuenta. Escribe un objeto JSON por línea.
import { createRequire } from 'node:module'
import { parseArgs } from 'node:util'
import { ROOM, say } from './servidor.mjs'

const require = createRequire(import.meta.url)
const { values: options, positionals: [port] } = parseArgs({
  allowPositionals: true,
  options: { cuantos: { type: 'string', default: '1' }, clave: { type: 'string' }, trampa: { type: 'boolean' } }
})
const { Room, Utils } = require('node-haxball')(undefined, {
  backend: { hostname: `127.0.0.1:${port}`, hostnameWs: `127.0.0.1:${port}`, secure: false }
})

for (let i = 1; i <= Number(options.cuantos); i++) {
  const name = `nodo ${i} ñ`
  const [, authObj] = await Utils.generateAuth()
  // Con pérdidas, a veces no le da tiempo a conectar: lo intenta otra vez, como haría cualquiera.
  let tries = 3
  let inside = false
  const enter = () => Room.join({ id: ROOM, password: options.clave ?? null, token: null, authObj }, {
    storage: { player_name: name, avatar: '🙂', geo: { lat: 0, lon: 0, flag: 'co' } },
    onOpen: (room) => {
      inside = true
      say({ dentro: name, id: room.currentPlayerId, mapa: room.stadium.name })
      room.onPlayerChat = (id, message) => {
        say({ oye: message, de: id, soy: name })
        if (message === '!eco' && id === 0) room.sendChat(`eco de ${name}`)
      }
      room.onAnnouncement = (message, color, style, sound) => say({ aviso: message, soy: name })
      room.onStadiumChange = (stadium) => say({ mapa: stadium.name, soy: name })
      if (options.trampa && i === 1) setTimeout(() => { const ball = room.gameState?.physicsState.discs[0]; if (ball) ball.pos.x += 5 }, 3000)
      setInterval(() => {
        const player = room.players.find((p) => p.id === room.currentPlayerId)
        const ball = room.gameState?.physicsState.discs[0].pos
        if (!player?.disc || !ball || Math.random() < 0.3) return
        const { x, y } = player.disc.pos
        const behind = player.team.id === 1 ? -10 : 10
        room.setKeyState((ball.x + behind > x + 2 ? 8 : ball.x + behind < x - 2 ? 4 : 0) | (ball.y > y + 2 ? 2 : ball.y < y - 2 ? 1 : 0) | (Math.random() < 0.5 ? 16 : 0))
      }, 100)
    },
    onClose: (error) => {
      if (!inside && error?.code === 2 && --tries > 0) return enter()
      say({ fuera: name, codigo: error?.code ?? null, motivo: error?.params ?? null })
    }
  })
  enter()
}
