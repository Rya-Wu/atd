export const W = (n) =>
  n.type === 'if' ? Math.max(384, Math.min(648, labels(n).length * 216)) : 192;
export const H = (n) => (n.type === 'if' ? 102 : n.type === 'approve' ? 94 : 62);
export function layoutRows(m) {
  const levels = {},
    rank = {},
    weight = {};
  let todo = m.nodes.slice();
  while (todo.length) {
    let ready = todo.filter((n) => m.edges.every(([a, b]) => b !== n.id || a in rank));
    if (!ready.length) return;
    for (let n of ready) {
      let ins = m.edges.filter((e) => e[1] === n.id);
      let k = (rank[n.id] = Math.max(0, ...ins.map((e) => rank[e[0]] + 1)));
      (levels[k] ??= []).push(n);
    }
    todo = todo.filter((n) => !(n.id in rank));
  }
  let y = 0;
  for (const layer of Object.values(levels)) {
    for (let n of layer) {
      let ins = m.edges.filter((e) => e[1] === n.id);
      weight[n.id] =
        ins.reduce(
          (sum, [a, , p]) =>
            sum +
            outX(
              m.nodes.find((v) => v.id === a),
              p,
            ),
          0,
        ) / (ins.length || 1);
    }
    layer.sort((a, b) => weight[a.id] - weight[b.id] || a.x - b.x);
    let x = -(layer.reduce((a, n) => a + W(n), 0) + (layer.length - 1) * 24) / 2;
    for (let n of layer) {
      n.x = x + W(n) / 2;
      n.y = y;
      x += W(n) + 24;
    }
    y += Math.max(...layer.map(H)) + 46;
  }
  return m;
}
export function labels(n) {
  return n.type === 'if'
    ? [...n.rules.map((r) => r.title), n.fallback]
    : n.type === 'approve'
      ? ['允许', '拒绝']
      : ['end', 'stop'].includes(n.type)
        ? []
        : [''];
}
// Priority and port position are independent. Keep wires in place when a rule moves.
export function slot(n, p) {
  return n.type === 'if' && p < n.rules.length
    ? n.rules.filter((r) => r.id < n.rules[p].id).length
    : p;
}
export function outX(n, p) {
  return n.x + W(n) * ((slot(n, p) + 0.5) / labels(n).length - 0.5);
}
function roundLine(list) {
  let pts = [];
  for (let pt of list) {
    let last = pts.at(-1),
      prev = pts.at(-2);
    if (last && pt[0] === last[0] && pt[1] === last[1]) continue;
    if (
      prev &&
      ((prev[0] === last[0] && last[0] === pt[0]) || (prev[1] === last[1] && last[1] === pt[1]))
    )
      pts.pop();
    pts.push(pt);
  }
  if (pts.length < 2) return '';
  let path = 'M' + pts[0];
  for (let i = 1; i < pts.length - 1; i++) {
    let a = pts[i - 1],
      b = pts[i],
      c = pts[i + 1],
      r = Math.min(
        7,
        Math.hypot(a[0] - b[0], a[1] - b[1]) / 2,
        Math.hypot(c[0] - b[0], c[1] - b[1]) / 2,
      );
    let near = (p) => b.map((v, k) => v + Math.sign(p[k] - v) * r);
    path += ' L' + near(a) + ' Q' + b + ' ' + near(c);
  }
  return path + ' L' + pts.at(-1);
}
export function curve(x, y, u, v, nodes) {
  let mid = (y + v) / 2;
  let path = [
    [x, y],
    [x, mid],
    [u, mid],
    [u, v],
  ];
  if (!nodes) return roundLine(path);
  let rects = nodes.map((n) => [
    n.x - W(n) / 2 - 10,
    n.y - 10,
    n.x + W(n) / 2 + 10,
    n.y + H(n) + 10,
  ]);
  const free = ([a, b], [c, d]) =>
    !rects.some(
      ([l, t, r, h]) =>
        Math.min(a, c) < r && Math.max(a, c) > l && Math.min(b, d) < h && Math.max(b, d) > t,
    );
  let start = [x, y + 15],
    end = [u, v - 12];
  if (v - y >= 28 && free(start, path[1]) && free(path[1], path[2]) && free(path[2], end))
    return roundLine(path);
  let X = [...new Set([x, u, ...rects.flatMap((r) => [r[0], r[2]])])].sort((a, b) => a - b);
  let Y = [...new Set([start[1], end[1], ...rects.flatMap((r) => [r[1], r[3]])])].sort(
    (a, b) => a - b,
  );
  let q = [{ i: X.indexOf(x), j: Y.indexOf(start[1]), axis: 1, len: 0, pts: [start] }],
    seen = new Set();
  // Favor a short, low-bend route. Bound routing work for dense hand-placed graphs.
  const score = ({ i, j, len }) => len + Math.abs(X[i] - u) + Math.abs(Y[j] - end[1]);
  while (q.length && seen.size < 1024) {
    q.sort((a, b) => score(b) - score(a));
    let { i, j, axis, len, pts } = q.pop(),
      key = i + ',' + j + ',' + axis;
    if (seen.has(key)) continue;
    seen.add(key);
    if (X[i] === u && Y[j] === end[1]) return roundLine([[x, y], ...pts, [u, v]]);
    for (let [di, dj] of [
      [1, 0],
      [-1, 0],
      [0, 1],
      [0, -1],
    ]) {
      let k = i + di,
        l = j + dj,
        pt = [X[k], Y[l]],
        dir = di ? 0 : 1;
      if (pt.includes(undefined) || !free(pts.at(-1), pt) || seen.has(k + ',' + l + ',' + dir))
        continue;
      q.push({
        i: k,
        j: l,
        axis: dir,
        len: len + Math.abs(X[i] - X[k]) + Math.abs(Y[j] - Y[l]) + (axis === dir ? 0 : 36),
        pts: [...pts, pt],
      });
    }
  }
  return roundLine(path);
}
