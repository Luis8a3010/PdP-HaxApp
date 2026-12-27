// Mapa inventado con todo lo que puede tener un mapa.
// Curvas de los dos signos, sesgos, uniones rígidas, elásticas y con holgura, gravedad y retroceso.
export const customStadium = (kickOffReset) => JSON.stringify({
  name: `Pruebas ñ 🙂 ${kickOffReset}`, width: 500, height: 240, spawnDistance: 150, kickOffReset, maxViewWidth: 900, cameraFollow: 'player',
  bg: { type: 'hockey', width: 420, height: 200, kickOffRadius: 60, cornerRadius: 40, goalLine: 30, color: '445566' },
  vertexes: [
    { x: -420, y: -200 }, { x: 420, y: -200 }, { x: 420, y: 200 }, { x: -420, y: 200 },
    { x: -100, y: -120, bCoef: 2 }, { x: 100, y: -120, cMask: ['ball', 'red'] }, { x: -80, y: 130 }, { x: 80, y: 130 },
    { x: 0, y: -60 }, { x: 0, y: 60 }
  ],
  segments: [
    { v0: 0, v1: 1, bias: 10 }, { v0: 1, v1: 2, curve: 40, bCoef: 1.2 }, { v0: 2, v1: 3, bias: -15 }, { v0: 3, v1: 0, curve: -35 },
    { v0: 4, v1: 5, curve: 120, color: 'ff0000' }, { v0: 6, v1: 7, curve: -200, bias: 8, vis: false }, { v0: 8, v1: 9, cMask: ['red', 'c0'], cGroup: ['c1', 'blueKO'] },
    { v0: 5, v1: 7, curve: 5 }
  ],
  planes: [{ normal: [0, 1], dist: -240 }, { normal: [0, -1], dist: -240 }, { normal: [1, 0], dist: -500 }, { normal: [-1, 0], dist: -500, bCoef: 0 }, { normal: [0.6, 0.8], dist: -430 }],
  goals: [{ p0: [-410, -90], p1: [-410, 90], team: 'red' }, { p0: [410, -90], p1: [410, 90], team: 'blue' }],
  discs: [
    { pos: [150, 30], radius: 14, invMass: 0.4, speed: [1, -2], cGroup: ['ball', 'kick', 'score'] },
    { pos: [-150, 30], radius: 6, invMass: 0, color: '00ff00' }, { pos: [-150, 70], radius: 9, invMass: 0.7, gravity: [0.01, 0.05] },
    { pos: [200, -80], radius: 8 }, { pos: [240, -80], radius: 8, damping: 0.9 }, { pos: [280, -60], radius: 5, invMass: 2 },
    { pos: [0, 180], radius: 8, invMass: 0 }, { pos: [30, 180], radius: 8, invMass: 0 }
  ],
  joints: [
    { d0: 2, d1: 3, length: 50 }, { d0: 4, d1: 5, length: [30, 60], color: 'ffff00' }, { d0: 5, d1: 6, strength: 0.05, length: 40 },
    { d0: 1, d1: 4, strength: 0.01, length: null }, { d0: 7, d1: 8, length: 20 }
  ],
  redSpawnPoints: [[-200, 0], [-200, 60]], blueSpawnPoints: [[200, 0]],
  playerPhysics: { radius: 13, bCoef: 0.7, invMass: 0.6, damping: 0.95, acceleration: 0.12, kickingAcceleration: 0.09, kickingDamping: 0.94, kickStrength: 6, kickback: 0.4, gravity: [0.002, 0], cGroup: ['c0'] },
  ballPhysics: { radius: 7, damping: 0.985, gravity: [0, 0.01] }
})
