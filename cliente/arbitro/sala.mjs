// Una sala de verdad, con node-haxball de anfitrión, sin salir de este PC:
//   node cliente/arbitro/sala.mjs [--clave x] [--mapa n] [--retraso ms] [--perdida 0..1] [--bots n] [--captcha]
// Hace también de servidor de conexión. Con --retraso o --perdida, los paquetes pasan por un
// intermediario que los atrasa y descarta. Con --captcha la sala pide un permiso, que da una
// página local con la misma forma que la de HaxBall. Escribe un objeto JSON por línea: primero el puerto
// y la sala, y después lo que ve el anfitrión.
import dgram from 'node:dgram'
import http from 'node:http'
import { createRequire } from 'node:module'
import { parseArgs } from 'node:util'
import { customStadium } from './mapa.mjs'

const require = createRequire(import.meta.url)
const { WebSocketServer } = require('ws')
const pako = require('pako')

const { values: options } = parseArgs({
  options: {
    clave: { type: 'string' }, mapa: { type: 'string', default: '0' }, retraso: { type: 'string', default: '0' },
    perdida: { type: 'string', default: '0' }, puerto: { type: 'string', default: '0' }, bots: { type: 'string', default: '3' },
    captcha: { type: 'boolean' }
  }
})
const delay = Number(options.retraso)
const loss = Number(options.perdida)
const ROOM = 'salalocal01'
const say = (data) => console.log(JSON.stringify(data))

// --- Servidor de conexión: pasa la oferta del jugador al anfitrión y devuelve la respuesta.
let host = null
let nextClient = 1
const clients = new Map()
const PERMIT = 'permiso-local'
// Como la oficial: el juego va en un marco de la misma página y se conecta con WebSocket.
const GAME = `<!doctype html><meta charset="utf-8"><body style="font:20px sans-serif"><p id="p"></p><button>No soy un robot</button><script>
  const room = new URLSearchParams(top.location.search).get('c')
  const join = (token) => {
    const socket = new WebSocket('ws://' + location.host + '/client?id=' + room + token)
    socket.onopen = () => fetch('/mal?conectada' + token)
    socket.onclose = (e) => { p.textContent = localStorage.getItem('player_name') + ': ' + e.code; fetch('/visto?' + e.code) }
  }
  document.querySelector('button').onclick = () => join('&token=${PERMIT}')
  // De mentira: se pulsa sola, para poder probar sin nadie delante.
  setTimeout(() => document.querySelector('button').click(), 3000)
  join('')
</script>`
const server = http.createServer((request, response) => {
  if (options.captcha && request.url.startsWith('/play')) {
    response.setHeader('content-type', 'text/html')
    return response.end('<!doctype html><iframe src="/juego" style="border:0;width:100%;height:90vh"></iframe>')
  }
  if (options.captcha && request.url === '/juego') {
    response.setHeader('content-type', 'text/html')
    return response.end(GAME)
  }
  if (options.captcha && !request.url.startsWith('/api')) say({ pagina: request.url })
  response.setHeader('content-type', 'application/json')
  const url = `ws://127.0.0.1:${server.address().port}/`
  response.end(JSON.stringify({ data: { action: 'connect', url, token: 'local' } }))
})
const sockets = new WebSocketServer({ server })
sockets.on('connection', (socket, request) => {
  const url = new URL(request.url, 'ws://127.0.0.1')
  if (url.pathname === '/host') {
    host = socket
    host.on('message', fromHost)
    host.send(Buffer.concat([Buffer.from([5, ROOM.length]), Buffer.from(ROOM)]))
    return
  }
  if (url.searchParams.get('id') !== ROOM || !host) return socket.close(4001)
  if (options.captcha && url.searchParams.get('token') !== PERMIT) {
    say({ captcha: 'sin permiso' })
    return socket.close(4004)
  }
  const id = nextClient++
  clients.set(id, socket)
  socket.on('close', () => clients.delete(id))
  socket.on('message', (message) => {
    const type = message[0]
    const head = Buffer.alloc(5)
    head[0] = type
    head.writeUInt32BE(id, 1)
    const ip = type === 1 ? Buffer.from([4, 127, 0, 0, 1]) : Buffer.alloc(0)
    if (type === 1 || type === 4) host.send(Buffer.concat([head, ip, message.subarray(1)]))
  })
})

async function fromHost(message) {
  const type = message[0]
  if (type !== 0 && type !== 1 && type !== 4) return
  const client = clients.get(message.readUInt32BE(1))
  if (!client) return
  if (type === 0) {
    if (message.length >= 7) client.close(message.readUInt16BE(5))
    return
  }
  let body = message.subarray(5)
  if (delay || loss) body = await throughRelay(body)
  client.send(Buffer.concat([Buffer.from([type]), body]))
}

// --- Intermediario: cambia las direcciones del anfitrión por las suyas.
const relays = new Map()
async function throughRelay(body) {
  const bytes = Buffer.from(pako.inflateRaw(body))
  const texts = []
  for (let at = 0; at < bytes.length;) {
    let length = 0
    for (let shift = 0, more = true; more; shift += 7) {
      length |= (bytes[at] & 127) << shift
      more = bytes[at++] > 127
    }
    texts.push(bytes.toString('latin1', at, at += length))
  }
  for (const [i, text] of texts.entries()) {
    for (const [whole, address, port] of text.matchAll(/candidate:\S+ \d \w+ \d+ (\d+\.\d+\.\d+\.\d+) (\d+) typ/g)) {
      const relayed = await relay(address, Number(port))
      texts[i] = texts[i].replaceAll(whole, whole.replace(` ${address} ${port} `, ` 127.0.0.1 ${relayed} `))
    }
  }
  return Buffer.from(pako.deflateRaw(Buffer.concat(texts.flatMap((t) => [varint(t.length), Buffer.from(t, 'latin1')]))))
}

function varint(value) {
  const bytes = []
  for (; value > 127; value >>= 7) bytes.push((value & 127) | 128)
  bytes.push(value)
  return Buffer.from(bytes)
}

function relay(address, port) {
  const key = `${address}:${port}`
  if (!relays.has(key)) {
    relays.set(key, new Promise((resolve) => {
      const outside = dgram.createSocket('udp4')
      const inside = new Map()
      const later = (send) => { if (Math.random() >= loss) setTimeout(send, delay * (0.8 + Math.random() * 0.4)) }
      outside.on('message', (packet, from) => {
        const client = `${from.address}:${from.port}`
        if (!inside.has(client)) {
          const socket = dgram.createSocket('udp4')
          socket.on('message', (reply) => later(() => outside.send(reply, from.port, from.address)))
          inside.set(client, socket)
        }
        later(() => inside.get(client).send(packet, port, address))
      })
      outside.bind(0, '127.0.0.1', () => resolve(outside.address().port))
    }))
  }
  return relays.get(key)
}

// --- Anfitrión.
await new Promise((resolve) => server.listen(Number(options.puerto), '127.0.0.1', resolve))
const port = server.address().port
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
