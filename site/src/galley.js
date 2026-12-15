// A single square-rigged galley. Local x runs from stern to bow. The waterline is y=0.
import * as T from 'three'
const v = (...args) => new T.Vector3(...args)
const { sin, cos, PI, pow, abs } = Math
const navy = 0x10283a,
  night = 0x091926,
  bronze = 0xb87932,
  gold = 0xffc76c,
  rope = 0x423831
const paint = new Map()
function mesh(parent, geometry, color) {
  if (!paint.has(color))
    paint.set(
      color,
      new T.MeshStandardMaterial({
        ...(color.isTexture ? { map: color } : { color }),
        roughness: 0.79,
        side: T.DoubleSide,
        metalness: color === gold ? 0.22 : 0,
      }),
    )
  const item = new T.Mesh(geometry, paint.get(color))
  parent.add(item)
  return item
}
function spar(parent, a, b, r, color, r2 = r) {
  const d = b.clone().sub(a)
  const m = mesh(parent, new T.CylinderGeometry(r2, r, d.length(), 9), color)
  m.position.lerpVectors(a, b, 0.5)
  m.quaternion.setFromUnitVectors(v(0, 1, 0), d.normalize())
  return m
}
function line(parent, points, r, color) {
  return mesh(
    parent,
    new T.TubeGeometry(new T.CatmullRomCurve3(points), Math.max(15, points.length), r, 6, false),
    color,
  )
}

// Indexed patches keep the plank seams and sail edges continuous as the boat moves.
function patch(parent, cols, rows, point, color) {
  const g = new T.PlaneGeometry(1, 1, cols, rows)
  const pos = g.attributes.position
  function update(t) {
    for (let i = 0; i < pos.count; i++) {
      const p = point((i % (cols + 1)) / cols, Math.floor(i / (cols + 1)) / rows, t)
      pos.setXYZ(i, p.x, p.y, p.z)
    }
    pos.needsUpdate = true
    g.computeVertexNormals()
  }
  update(0)
  const { material } = mesh(parent, g, color)
  return { material, update }
}

function fabric(canvas) {
  const texture = new T.CanvasTexture(canvas)
  texture.colorSpace = T.SRGBColorSpace
  texture.anisotropy = 4
  return texture
}

function tartan() {
  const c = document.createElement('canvas')
  c.width = c.height = 1024
  const ctx = c.getContext('2d')
  ctx.fillStyle = '#06806b'
  ctx.fillRect(0, 0, 1024, 1024)
  for (let axis = 0; axis < 2; axis++) {
    for (let i = 0; i < 1024; i += 256) {
      for (const [x, w, ink] of [
        [54, 108, '#092249c2'],
        [38, 21, '#031927df'],
        [161, 18, '#02151cdd'],
        [7, 7, '#002c2ee8'],
        [205, 8, '#003132ee'],
        [86, 4, '#18807692'],
        [128, 4, '#257f7a94'],
      ]) {
        ctx.fillStyle = ink
        ctx.fillRect(i + x, 0, w, 1024)
      }
    }
    ctx.translate(1024, 0)
    ctx.rotate(PI / 2)
  }
  // Show one full horizontal band, even on a small pennant.
  const texture = fabric(c)
  texture.repeat.set(0.86, 0.27)
  texture.offset.set(0.07, 0.22)
  return texture
}

function sailcloth() {
  const c = document.createElement('canvas')
  c.width = c.height = 1024
  const ctx = c.getContext('2d')
  ctx.fillStyle = '#f3eee0'
  ctx.fillRect(0, 0, 1024, 1024)
  // Reinforced linen seams, with a narrow warm selvage on the four edges.
  for (let x = 0; x < 1024; x += 128) {
    const grad = ctx.createLinearGradient(x, 0, x + 128, 0)
    grad.addColorStop(0, '#fffcf46a')
    grad.addColorStop(0.6, '#ffefb000')
    grad.addColorStop(1, '#5e443423')
    ctx.fillStyle = grad
    ctx.fillRect(x, 0, 128, 1024)
    ctx.fillStyle = '#926f543d'
    ctx.fillRect(x, 0, 2, 1024)
  }
  ctx.strokeStyle = '#b78e5d'
  ctx.lineWidth = 8
  ctx.strokeRect(3, 3, 1018, 1018)
  ctx.strokeStyle = '#bc9b78'
  ctx.lineWidth = 1.8
  ctx.strokeRect(13, 13, 998, 998)
  return fabric(c)
}

function shell(u, h, side) {
  const tip = pow(abs(u), 5)
  const beam = 1.24 * (1 - pow(abs(u), 2.45)) * (0.5 + 0.5 * sin(h * 1.75))
  return v(u * (4.45 + 0.62 * h), -0.48 + 1.66 * h + tip * (1.1 + h * (0.32 + 0.12 * u)), side * beam)
}
function hull(boat) {
  for (const side of [-1, 1]) {
    for (let n = 0; n < 9; n++) {
      const ink = [night, night, 0x132b35, 0x173342, navy, 0x1a3944, 0x102638, 0x16565b, navy][n]
      patch(boat, 58, 2, (u, f) => shell(2 * u - 1, (n + f) / 9, side), ink)
      line(
        boat,
        Array.from({ length: 49 }, (_, i) => shell(i / 24 - 1, n / 9, side)),
        n === 7 ? 0.028 : 0.017,
        n === 7 ? bronze : night,
      )
    }
    for (const [h, r, ink] of [
      [1, 0.064, bronze],
      [1.02, 0.026, gold],
      [0.51, 0.022, gold],
    ]) {
      line(
        boat,
        Array.from({ length: 49 }, (_, i) => shell(i / 24 - 1, h, side)),
        r,
        ink,
      )
    }
    for (let i = -4; i <= 4; i++) {
      const p = shell(i * 0.163, 0.83, side)
      const shield = new T.Group()
      shield.position.set(p.x, p.y, 1.035 * p.z)
      shield.rotation.y = (0.24 * i * side) / 2
      boat.add(shield)
      const center = v(0, 0, 0)
      spar(shield, center, v(0, 0, 0.094 * side), 0.332, 0x9d5d30)
      spar(shield, center, v(0, 0, 0.11 * side), 0.304, i % 2 === 0 ? 0x0b6d62 : 0x172d43)
      const rim = mesh(shield, new T.TorusGeometry(0.301, 0.019, 6, 28), gold)
      rim.position.z = 0.116 * side
      const boss = mesh(shield, new T.SphereGeometry(0.088, 12, 8), gold)
      boss.position.z = 0.115 * side
    }
    for (let i = -4; i <= 3; i++) {
      const p = shell((i + 0.5) * 0.163, 0.99, side)
      const end = p.clone().add(v(-1.33, -p.y - 0.11, side * 2.35))
      const blade = p.clone().lerp(end, 0.72)
      spar(boat, p, end, 0.034, 0xbb844a)
      spar(boat, blade, end, 0.069, 0x83502e, 0.107)
    }
  }
  patch(boat, 60, 5, (u, h) => shell(2 * u - 1, 0.82, h * 2 - 1), 0x9c572e)
  for (let i = -4; i < 5; i++)
    spar(boat, shell(0.17 * i, 0.96, -1), shell(0.17 * i, 0.96, 1), 0.071, 0x6e3d26)
  for (const side of [-1, 1]) {
    const shape = [
      shell(side * 0.984, 0.24, 0),
      shell(side, 0.9, 0),
      v(side * 5.11, 2.96, 0),
      v(side * 5.26, 3.31, 0),
      v(side * 5.52, 3.42, 0),
      v(side * 5.66, 3.34, 0),
    ]
    if (side < 0) for (const p of shape.slice(2)) p.y -= 0.36
    line(boat, shape, 0.137, navy)
    line(
      boat,
      shape.map((p) => p.clone().add(v(0, 0, 0.129))),
      0.029,
      gold,
    )
    line(boat, shape.slice(2), 0.152, bronze)
    const cap = shape.at(-1)
    spar(boat, cap, v(cap.x + 0.16 * side, cap.y - 0.14, 0), 0.145, gold, 0.02)
    mesh(boat, new T.SphereGeometry(0.064, 10, 8), night).position.copy(shape.at(-2)).z = 0.14
    for (let i = 0; i < 3; i++)
      spar(
        boat,
        shape[2].clone().add(v(0, i * 0.052, 0)),
        shape[2].clone().add(v(0, i * 0.052 + 0.03, 0)),
        0.164,
        gold,
      )
  }
}

export function galley() {
  const ship = new T.Group()
  hull(ship)
  spar(ship, v(0, 0.6, 0), v(0, 9.3, 0), 0.111, 0x6d4126, 0.061)
  const flag = patch(
    ship,
    24,
    5,
    (u, f, t) =>
      v(
        -u * 2.55,
        9.22 - f * (0.85 - 0.24 * u) + 0.12 * u * sin(u * 7 - 2.6 * t),
        0.19 * u * sin(u * 9 - 3 * t),
      ),
    tartan(),
  )
  mesh(ship, new T.SphereGeometry(0.092, 12, 8), gold).position.y = 9.34
  for (const side of [-1, 1]) {
    line(ship, [v(0, 8.63, -0.1), v(side * 2.13, 5.16, -0.36), shell(side * 0.938, 1, -1)], 0.018, rope)
    line(
      ship,
      [v(0, 8.5, 0.05), v(side * 1.86, 7.97, 0.15), v(3.6 * side, 7.85 + side * 0.4, 0.2)],
      0.018,
      rope,
    )
    line(ship, [v(0, 5.6, 0), v(1.45 * side, 2.6, -0.36), shell(side * 0.59, 1, 1)], 0.015, rope)
  }
  const yard = (x) => v(x, 7.9 + 0.11 * x, 0.18)
  spar(ship, yard(-3.94), yard(3.94), 0.085, 0x744027)
  for (let i = -9; i <= 9; i++) spar(ship, yard(i * 0.412), yard(i * 0.412 + 0.04), 0.095, 0xe7ba79)
  const sailPoint = (u, f, t) => {
    const span = sin(PI * f)
    const x = (2 * u - 1) * (3.57 - 0.17 * f) + span * (0.68 + 0.09 * cos(1.6 * t))
    const depth = span * (0.93 + 0.24 * sin(PI * u) + 0.06 * cos(1.65 * t + u * 4))
    const pleat = 0.036 * cos(16 * u * PI + 0.35 * sin(t + f * 6)) * (0.6 + f)
    return v(
      x,
      7.85 + 0.11 * x - 5.36 * f + f * (0.72 * sin(PI * u) + 0.06 * sin(14 * u + 2 * t)),
      0.23 + depth + pleat,
    )
  }
  const sail = patch(ship, 80, 22, sailPoint, sailcloth())
  // Diffuse skylight passes through the linen even on the shaded side of a fold.
  sail.material.color.setHex(0xccccd0)
  sail.material.emissive.setHex(0xfff6e5)
  sail.material.emissiveIntensity = 0.36
  for (const side of [-1, 1]) {
    const u = side > 0 ? 1 : 0
    const clew = sailPoint(u, 1, 0)
    line(ship, [clew, shell(side * 0.93, 1, 1)], 0.022, rope)
    line(ship, [clew, shell(side * 0.55, 1, 1)], 0.018, rope)
    line(ship, [yard(side * 3.89), v(side * 4.52, 4.1, -0.35), shell(side * 0.99, 1, 1)], 0.015, rope)
  }
  function update(t, yaw) {
    ship.rotation.set(0.022 * sin(t * 1.7), -0.43 + yaw, 0.018 * sin(t * 1.27 - 0.1), 'YXZ')
    ship.position.y = 0.07 * sin(t * 1.43)
    sail.update(t)
    flag.update(t)
  }
  return { ship, update }
}
