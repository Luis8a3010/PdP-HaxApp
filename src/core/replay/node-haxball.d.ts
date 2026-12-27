declare module 'pako'

declare module 'node-haxball/src/api.js' {
  const abcHaxballAPI: (window: object, config: object) => {
    Replay: { read(bytes: Uint8Array, callbacks: object): import('./engine').ReplayReader }
  }
  export default abcHaxballAPI
}
