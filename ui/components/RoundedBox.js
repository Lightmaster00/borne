// A box with every edge and corner rounded, as a mesh for Qt Quick 3D's ProceduralMesh (the game
// case, its halves, its contents, Case3D.qml). Millimetres; centred on the origin.
//   build(w, h, d, r, opts) → { positions, normals, uv0s, uv1s, indexes, groups: [[offset, count] ×4] }
// The triangles come in four groups, one material each: 0 the front (+z), 1 the back (−z),
// 2 a side, the spine (the right one, +x; the left one, −x, with opts.spineLeft), 3 the rest
// (the other side, top, bottom).
// uv0 spans each face's picture (the spine's from opts.spineU[0] at the front to [1] at the back
// seen from outside, so the two halves of a case share one spine picture); uv1 is in millimetres / 40, for
// the surfaces' tiled textures. opts.noTop leaves the top (+y) open (a box with its flap lifted).
.pragma library

function rows(half, inner, n) {
    // Evenly over the flat part, then fine rows round the edge.
    const pts = []
    for (let i = 0; i <= n; i++) pts.push(-inner + 2 * inner * i / n)
    if (half - inner > 1e-6) {
        for (let k = 1; k <= 8; k++) {
            const t = inner + (half - inner) * (1 - Math.cos(k / 8 * Math.PI / 2))
            pts.push(t); pts.push(-t)
        }
    }
    pts.sort((a, b) => a - b)
    return pts.filter((p, i) => i === 0 || Math.abs(p - pts[i - 1]) > 1e-6)
}

function build(w, h, d, r, opts) {
    opts = opts || {}
    const su = opts.spineU || [0, 1]
    r = Math.max(0, Math.min(r, w / 2 - 0.01, h / 2 - 0.01, d / 2 - 0.01))
    const hx = w / 2, hy = h / 2, hz = d / 2
    const ix = hx - r, iy = hy - r, iz = hz - r
    const P = [], N = [], T = [], S = [], I = [[], [], [], []]
    function place(x, y, z) {
        // Onto the rounded box: the nearest point of the inner box, then out by r.
        const cx = Math.max(-ix, Math.min(ix, x)), cy = Math.max(-iy, Math.min(iy, y)), cz = Math.max(-iz, Math.min(iz, z))
        let dx = x - cx, dy = y - cy, dz = z - cz
        const l = Math.hypot(dx, dy, dz)
        if (l < 1e-9) {
            // On a flat face: its normal.
            const ax = Math.abs(x) / hx, ay = Math.abs(y) / hy, az = Math.abs(z) / hz
            if (ax >= ay && ax >= az) { dx = Math.sign(x); dy = 0; dz = 0 }
            else if (ay >= az) { dx = 0; dy = Math.sign(y); dz = 0 }
            else { dx = 0; dy = 0; dz = Math.sign(z) }
        } else { dx /= l; dy /= l; dz /= l }
        return [[cx + dx * r, cy + dy * r, cz + dz * r], [dx, dy, dz]]
    }
    function face(g, us, vs, at, uv) {
        const base = P.length
        for (const v of vs) for (const u of us) {
            const q = place.apply(null, at(u, v))
            P.push(q[0]); N.push(q[1]); T.push(uv(u, v)); S.push([u / 40, v / 40])
        }
        const cols = us.length
        for (let j = 0; j < vs.length - 1; j++) for (let i = 0; i < cols - 1; i++) {
            const a = base + j * cols + i, b = a + 1, c = a + cols, e = c + 1
            // Wound to face outwards.
            const pa = P[a], pb = P[b], pc = P[c], n = N[a]
            const ux = pb[0] - pa[0], uy = pb[1] - pa[1], uz = pb[2] - pa[2]
            const vx = pc[0] - pa[0], vy = pc[1] - pa[1], vz = pc[2] - pa[2]
            const dot = (uy * vz - uz * vy) * n[0] + (uz * vx - ux * vz) * n[1] + (ux * vy - uy * vx) * n[2]
            if (dot >= 0) I[g].push(a, b, c, b, e, c)
            else I[g].push(a, c, b, b, c, e)
        }
    }
    const xs = rows(hx, ix, opts.nx || 20), ys = rows(hy, iy, opts.ny || 28), zs = rows(hz, iz, opts.nz || 3)
    face(0, xs, ys, (u, v) => [u, v, hz], (u, v) => [(u + hx) / w, (v + hy) / h])
    face(1, xs, ys, (u, v) => [-u, v, -hz], (u, v) => [(u + hx) / w, (v + hy) / h])
    if (opts.spineLeft) {
        face(2, zs, ys, (u, v) => [-hx, v, u], (u, v) => [su[1] - (su[1] - su[0]) * (u + hz) / d, (v + hy) / h])
        face(3, zs, ys, (u, v) => [hx, v, -u], (u, v) => [1 - (u + hz) / d, (v + hy) / h])
    } else {
        face(2, zs, ys, (u, v) => [hx, v, -u], (u, v) => [su[0] + (su[1] - su[0]) * (u + hz) / d, (v + hy) / h])
        face(3, zs, ys, (u, v) => [-hx, v, u], (u, v) => [(u + hz) / d, (v + hy) / h])
    }
    if (!opts.noTop) face(3, xs, zs, (u, v) => [u, hy, -v], (u, v) => [(u + hx) / w, (v + hz) / d])
    face(3, xs, zs, (u, v) => [u, -hy, v], (u, v) => [(u + hx) / w, (v + hz) / d])
    const positions = [], normals = [], uv0s = [], uv1s = [], indexes = [], groups = []
    for (let i = 0; i < P.length; i++) {
        positions.push(Qt.vector3d(P[i][0], P[i][1], P[i][2]))
        normals.push(Qt.vector3d(N[i][0], N[i][1], N[i][2]))
        uv0s.push(Qt.vector2d(T[i][0], T[i][1]))
        uv1s.push(Qt.vector2d(S[i][0], S[i][1]))
    }
    let at = 0
    for (let g = 0; g < 4; g++) {
        for (const k of I[g]) indexes.push(k)
        groups.push([at, I[g].length])
        at += I[g].length
    }
    return { positions: positions, normals: normals, uv0s: uv0s, uv1s: uv1s, indexes: indexes, groups: groups }
}

// A flat disc (a CD, DVD or Blu-ray): radius R, its centre hole radius hole, thickness t, its
// clear hub out to radius clear. Groups: 0 the label side (+z) from the hub out, uv0 across the
// label's square; 1 the data side (−z), uv0 likewise (its rainbow sheen); 2 the clear hub, both
// sides; 3 the rims.
function disc(R, hole, t, clear) {
    clear = clear || R * 0.36
    const P = [], N = [], T = [], I = [[], [], [], []]
    const n = 128
    function ringFace(g, z, nz, rings) {
        const base = P.length
        for (const rr of rings) for (let i = 0; i <= n; i++) {
            const a = i / n * Math.PI * 2, x = Math.cos(a) * rr, y = Math.sin(a) * rr
            P.push([x, y, z]); N.push([0, 0, nz]); T.push([0.5 + x / (2 * R), 0.5 + y / (2 * R)])
        }
        for (let j = 0; j < rings.length - 1; j++) for (let i = 0; i < n; i++) {
            const a = base + j * (n + 1) + i, b = a + 1, c = a + n + 1, e = c + 1
            if (nz > 0) I[g].push(a, c, b, b, c, e)
            else I[g].push(a, b, c, b, e, c)
        }
    }
    function rim(rr, out) {
        const base = P.length
        for (const z of [-t / 2, t / 2]) for (let i = 0; i <= n; i++) {
            const a = i / n * Math.PI * 2, cx = Math.cos(a), cy = Math.sin(a)
            P.push([cx * rr, cy * rr, z]); N.push([cx * out, cy * out, 0]); T.push([i / n, 0])
        }
        for (let i = 0; i < n; i++) {
            const a = base + i, b = a + 1, c = a + n + 1, e = c + 1
            if (out > 0) I[3].push(a, c, b, b, c, e)
            else I[3].push(a, b, c, b, e, c)
        }
    }
    const outer = [clear, (clear + R) / 2, R - 1, R]
    const hub = [hole, hole + 1.5, (hole + clear) / 2, clear]
    ringFace(0, t / 2, 1, outer)
    ringFace(1, -t / 2, -1, outer)
    ringFace(2, t / 2, 1, hub)
    ringFace(2, -t / 2, -1, hub)
    rim(R, 1)
    rim(hole, -1)
    const positions = [], normals = [], uv0s = [], uv1s = [], indexes = [], groups = []
    for (let i = 0; i < P.length; i++) {
        positions.push(Qt.vector3d(P[i][0], P[i][1], P[i][2]))
        normals.push(Qt.vector3d(N[i][0], N[i][1], N[i][2]))
        uv0s.push(Qt.vector2d(T[i][0], T[i][1]))
        uv1s.push(Qt.vector2d(P[i][0] / 40, P[i][1] / 40))
    }
    let at = 0
    for (let g = 0; g < 4; g++) {
        for (const k of I[g]) indexes.push(k)
        groups.push([at, I[g].length])
        at += I[g].length
    }
    return { positions: positions, normals: normals, uv0s: uv0s, uv1s: uv1s, indexes: indexes, groups: groups }
}
