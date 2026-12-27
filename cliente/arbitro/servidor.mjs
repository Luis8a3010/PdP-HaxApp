// Servidor de conexión de mentira, como el de HaxBall pero en este PC: pasa la oferta de cada
// jugador al anfitrión y devuelve la respuesta. Lo usa `sala.mjs`; solo, espera a que la app cree la sala:
//   node cliente/arbitro/servidor.mjs [--puerto n] [--retraso ms] [--perdida 0..1] [--captcha] [--permiso]
// Con --retraso o --perdida, los paquetes pasan por un intermediario que los atrasa y descarta.
// Con --captcha hace falta un permiso para entrar, y con --permiso, para crear la sala. Los da
// una página local con la misma forma que la de HaxBall. Escribe un objeto JSON por línea.
import dgram from 'node:dgram'
import http from 'node:http'
import { createRequire } from 'node:module'
import { pathToFileURL } from 'node:url'
import { parseArgs } from 'node:util'

const require = createRequire(import.meta.url)
const { WebSocketServer } = require('ws')
const pako = require('pako')

export const ROOM = 'salalocal01'
export const say = (data) => console.log(JSON.stringify(data))

export async function startServer({ puerto = '0', retraso = '0', perdida = '0', cortes = '0', saltos = '0', captcha = false, permiso = false }) {
  const delay = Number(retraso)
  const loss = Number(perdida)
  // Cada 5 segundos no pasa nada durante este tiempo, como un wifi que se cae y vuelve.
  const cut = Number(cortes)
  // Y de cada 16 segundos, en la mitad los paquetes tardan esto de más: una red que va y viene.
  const jump = Number(saltos)
  const extra = () => (Date.now() % 16000 < 8000 ? jump : 0)
  const down = () => Date.now() % 5000 < cut

  let host = null
  let nextClient = 1
  let captchaToJoin = captcha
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
  // La de los anfitriones: un formulario que devuelve el permiso escrito en la página.
  const HOST_PAGE = `<!doctype html><meta charset="utf-8"><h1>Permiso para crear salas</h1>
    <form action="/api/getheadlesstoken" method="POST"><label><input type="checkbox" required> No soy un robot</label> <input type="submit" value="Submit"></form>
    <script>setTimeout(() => { document.querySelector('[type=checkbox]').checked = true; document.querySelector('form').submit() }, 3000)</script>`
  // Cada corte lo cambia, como si hubiera caducado.
  let permit = 1
  const hostPermit = () => `thr1.permiso_local-${permit}.x`
  const server = http.createServer(async (request, response) => {
    let form = ''
    for await (const part of request) form += part
    if (request.url === '/headlesstoken' || request.url === '/api/getheadlesstoken') {
      response.setHeader('content-type', 'text/html')
      return response.end(request.method === 'GET' ? HOST_PAGE : `<!doctype html><pre>Token: "${hostPermit()}"</pre>`)
    }
    if (captcha && request.url.startsWith('/play')) {
      response.setHeader('content-type', 'text/html')
      return response.end('<!doctype html><iframe src="/juego" style="border:0;width:100%;height:90vh"></iframe>')
    }
    if (captcha && request.url === '/juego') {
      response.setHeader('content-type', 'text/html')
      return response.end(GAME)
    }
    if (captcha && !request.url.startsWith('/api')) say({ pagina: request.url })
    response.setHeader('content-type', 'application/json')
    if (request.url === '/api/host' && permiso) {
      const token = new URLSearchParams(form).get('token')
      say({ permiso: token })
      if (token !== hostPermit()) return response.end(JSON.stringify({ data: { action: 'recaptcha', sitekey: 'x' } }))
    }
    const url = `ws://127.0.0.1:${server.address().port}/`
    response.end(JSON.stringify({ data: { action: 'connect', url: url + (request.url === '/api/host' ? 'host' : ''), token: 'local' } }))
  })
  const sockets = new WebSocketServer({ server })
  sockets.on('connection', (socket, request) => {
    const url = new URL(request.url, 'ws://127.0.0.1')
    if (url.pathname === '/host') {
      host = socket
      host.on('message', fromHost)
      host.on('close', () => { if (host === socket) { host = null; say({ anfitrion: 'se fue' }) } })
      host.send(Buffer.concat([Buffer.from([6]), Buffer.from('thr1.renovado')]))
      host.send(Buffer.concat([Buffer.from([5, ROOM.length]), Buffer.from(ROOM)]))
      return
    }
    if (url.searchParams.get('id') !== ROOM || !host) return socket.close(4001)
    if (captchaToJoin && url.searchParams.get('token') !== PERMIT) {
      say({ captcha: 'sin permiso' })
      return socket.close(4004)
    }
    const id = nextClient++
    clients.set(id, socket)
    socket.on('close', () => clients.delete(id))
    socket.on('message', (message) => {
      const type = message[0]
      if (!host) return socket.close(4001)
      if (through && (type === 1 || type === 4)) message = withoutCandidates(message)
      if (!message) return
      const head = Buffer.alloc(5)
      head[0] = type
      head.writeUInt32BE(id, 1)
      const ip = type === 1 ? Buffer.from([4, 127, 0, 0, 1]) : Buffer.alloc(0)
      if (type === 1 || type === 4) host.send(Buffer.concat([head, ip, message.subarray(1)]))
    })
  })

  /** Sin sus direcciones, el jugador solo puede hablar con el anfitrión por el intermediario. */
  const through = delay || loss || cut || jump
  function withoutCandidates(message) {
    if (message[0] === 4) return null
    const content = Buffer.from(pako.inflateRaw(message.subarray(1)))
    const { value: sdp, end } = varintAt(content, 1)
    const list = varintAt(content, end + sdp)
    const clean = content.toString('latin1', end, end + sdp).replaceAll(/a=candidate.*\r\n/g, '')
    return Buffer.concat([Buffer.from([1]), Buffer.from(pako.deflateRaw(Buffer.concat([content.subarray(0, 1),
      varint(clean.length), Buffer.from(clean, 'latin1'), Buffer.from('\x02[]'), content.subarray(list.end + list.value)])))])
  }

  function varintAt(bytes, at) {
    let value = 0
    for (let shift = 0, more = true; more; shift += 7) {
      value |= (bytes[at] & 127) << shift
      more = bytes[at++] > 127
    }
    return { value, end: at }
  }

  async function fromHost(message) {
    const type = message[0]
    if (type === 7) say({ lista: message.subarray(1).toString('hex') })
    if (type === 9) { captchaToJoin = message[1] === 1; say({ pideCaptcha: captchaToJoin }) }
    if (type !== 0 && type !== 1 && type !== 4) return
    const client = clients.get(message.readUInt32BE(1))
    if (!client) return
    if (type === 0) {
      if (message.length >= 7) client.close(message.readUInt16BE(5))
      return
    }
    let body = message.subarray(5)
    if (through) body = await throughRelay(body)
    client.send(Buffer.concat([Buffer.from([type]), body]))
    // node-haxball no hace caso a las direcciones que vienen con la respuesta: se repiten sueltas.
    if (type === 1 && through) {
      const answer = Buffer.from(pako.inflateRaw(body))
      const { value, end } = varintAt(answer, 0)
      const list = varintAt(answer, end + value)
      for (const candidate of JSON.parse(answer.toString('utf8', list.end))) {
        const text = Buffer.from(JSON.stringify(candidate))
        client.send(Buffer.concat([Buffer.from([4]), Buffer.from(pako.deflateRaw(Buffer.concat([varint(text.length), text])))]))
      }
    }
  }

  // --- Intermediario: cambia las direcciones del anfitrión por las suyas.
  const relays = new Map()
  async function throughRelay(body) {
    const bytes = Buffer.from(pako.inflateRaw(body))
    const texts = []
    for (let at = 0; at < bytes.length;) {
      const { value, end } = varintAt(bytes, at)
      texts.push(bytes.toString('latin1', end, at = end + value))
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
        const later = (send) => { if (Math.random() >= loss && !down()) setTimeout(send, (delay + extra()) * (0.8 + Math.random() * 0.4)) }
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

  await new Promise((resolve) => server.listen(Number(puerto), '127.0.0.1', resolve))
  return {
    port: server.address().port,
    /** Corta la conexión con el anfitrión, como cuando se cae el servidor de HaxBall. */
    dropHost: () => {
      permit++
      host?.terminate()
    }
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { values } = parseArgs({
    options: {
      puerto: { type: 'string' }, retraso: { type: 'string' }, perdida: { type: 'string' }, cortes: { type: 'string' }, saltos: { type: 'string' },
      captcha: { type: 'boolean' }, permiso: { type: 'boolean' }
    }
  })
  const { port, dropHost } = await startServer(values)
  say({ puerto: port })
  // «corta» por la entrada deja sin servidor a la sala.
  process.stdin.on('data', (text) => { if (String(text).includes('corta')) dropHost() })
}
