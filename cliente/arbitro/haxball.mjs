// node-haxball con un reloj propio y sin acceso a la red.
import { createRequire } from 'node:module'

const require = createRequire(import.meta.url)
const createApi = require('node-haxball/src/api.js')

class Unavailable {
  constructor() { throw new Error('Sin acceso a la red') }
}

export function createHaxball() {
  let now = 0
  let nextId = 0
  const frames = new Map()
  const api = createApi({
    setTimeout, clearTimeout, setInterval, clearInterval, console,
    requestAnimationFrame: (callback) => { frames.set(++nextId, callback); return nextId },
    cancelAnimationFrame: (id) => { frames.delete(id) },
    performance: { now: () => now },
    crypto: globalThis.crypto,
    RTCPeerConnection: Unavailable, RTCIceCandidate: Unavailable, RTCSessionDescription: Unavailable,
    WebSocket: Unavailable,
    fetch: () => { throw new Error('Sin acceso a la red') },
    JSON5: require('json5'),
    pako: require('pako')
  }, {})
  return {
    api,
    advance(ms) {
      now += ms
      const pending = [...frames.values()]
      frames.clear()
      for (const callback of pending) callback()
    }
  }
}
