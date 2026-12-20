import { workerStates } from './flow-model';
import { useLayoutEffect, useRef, useState } from 'react';
import {
  Terminal,
  GitBranch,
  MessagesSquare,
  Bot,
  Combine,
  Split,
  ShieldCheck,
  FileCheck2,
  CircleStop,
  Minus,
  Plus,
  Maximize,
} from 'lucide-react';
import { Button } from './hint-button';
import { H, W, slot, labels, curve, outX } from './flow-layout';

const icons = {
  start: Terminal,
  bot: Bot,
  join: Combine,
  if: Split,
  approve: ShieldCheck,
  end: FileCheck2,
  stop: CircleStop,
};
export function RunCanvas({ flow, workers, onSelect }) {
  return (
    <div className="flex size-full flex-col">
      <Canvas
        flow={flow}
        workers={workers}
        edit={(id) => {
          const w = workers.find((x) => x.nodeId === id);
          if (w) onSelect(w.id);
        }}
      />
    </div>
  );
}
function Card({ n, cmd, armed, send, open, state }) {
  const Icon =
    n.source === 'git' ? GitBranch : n.source === 'feishu' ? MessagesSquare : icons[n.type];
  const ports = labels(n);
  const caption =
    n.type === 'start'
      ? '/' + cmd
      : n.type === 'if'
        ? n.match === 'first'
          ? '按编号优先，首个命中'
          : '同时执行所有命中'
        : n.type === 'bot' && !n.bot
          ? '请选择 Bot'
          : n.job;
  return (
    <div
      data-id={n.id}
      data-progress={state}
      data-source={n.type === 'bot' ? n.source : undefined}
      data-type={n.type}
      className="flow-card"
      style={{
        '--width': W(n) + 'px',
        '--height': H(n) + 'px',
        '--x': n.x - W(n) / 2 + 'px',
        '--y': n.y + 'px',
      }}
    >
      <button
        type="button"
        className="flex h-15 w-full cursor-grab items-center gap-3 px-3 text-left active:cursor-grabbing"
        aria-label={(state ? '查看' : '编辑') + n.name}
        onClick={(e) => {
          if (!e.detail) open(n.id);
        }}
      >
        <span className="flow-icon">
          <Icon size={17} />
        </span>
        <span className="grid min-w-0 gap-0.5">
          <b className="truncate text-sm font-semibold">{n.name}</b>
          <span className="truncate text-xs text-muted-foreground">
            {state && <b className="mr-1">{workerStates[state] || state}</b>}
            {caption}
          </span>
        </span>
      </button>
      {ports.length > 1 && (
        <div className="flex flex-1 items-stretch border-t bg-muted/40">
          {ports.map((name, p) => {
            const r = n.rules?.[p],
              t = r?.tests[0];
            return (
              <span
                key={p}
                className="flex min-w-0 flex-1 items-center justify-center gap-1 border-l px-1 text-xs"
                style={{ '--order': slot(n, p) }}
              >
                {r && n.match === 'first' ? (
                  <span className="rounded-sm bg-ring/10 px-1 text-ring">{p + 1}</span>
                ) : (
                  <span className="size-1.5 shrink-0 rounded-full bg-muted-foreground" />
                )}
                <b className="truncate font-medium">{name}</b>
                {t && (
                  <span className="truncate text-muted-foreground">
                    {t.op} {t.value}
                    {r.tests.length > 1 ? ' +' + (r.tests.length - 1) : ''}
                  </span>
                )}
              </span>
            );
          })}
        </div>
      )}
      {!state && n.type !== 'start' && (
        <button
          aria-label={n.name + '输入'}
          className="flow-port"
          onClick={(e) => {
            if (!e.detail) open(n.id);
          }}
        />
      )}
      {!state &&
        ports.map((name, p) => (
          <button
            type="button"
            key={p}
            data-port={p}
            className="flow-port"
            aria-label={n.name + '输出' + name}
            aria-pressed={armed?.id === n.id && armed.p === p}
            style={{ '--port': ((slot(n, p) + 0.5) * 100) / ports.length + '%' }}
            onClick={(e) => {
              if (!e.detail) send({ id: n.id, p });
            }}
          />
        ))}
    </div>
  );
}

function paths(nodes, edges, readonly, drag) {
  const find = (id) => nodes.find((n) => n.id === id);
  return edges.map(([a, b, p], i) => {
    const from = find(a),
      to = find(b);
    const path = curve(
      outX(from, p),
      from.y + H(from),
      to.x,
      to.y - (readonly ? 0 : 5),
      drag ? null : nodes,
    );
    if (readonly)
      return (
        <path
          key={i}
          d={path}
          className="flow-wire pointer-events-none"
          stroke="currentColor"
          strokeWidth={1.6}
        />
      );
    return (
      <g key={i} className="flow-wire" data-edge={i} aria-hidden="true">
        <path d={path} stroke="transparent" strokeWidth={14} />
        <path d={path} stroke="currentColor" strokeWidth={1.6} />
      </g>
    );
  });
}

export function Canvas({ flow, change, edit, armed, arm, connect, reset, workers }) {
  const ref = useRef(null),
    gesture = useRef(null);
  const [view, set] = useState({ x: 0, y: 0, z: 1 });
  const [moving, move] = useState(null);
  const nodes = moving?.node
    ? flow.nodes.map((n) => (n.id === moving.node.id ? moving.node : n))
    : flow.nodes;
  const latest = useRef(flow);
  useLayoutEffect(() => {
    latest.current = flow;
  }, [flow]);
  function fit() {
    const ns = latest.current.nodes;
    const left = Math.min(...ns.map((n) => n.x - W(n) / 2)),
      right = Math.max(...ns.map((n) => n.x + W(n) / 2));
    const top = Math.min(...ns.map((n) => n.y)),
      bottom = Math.max(...ns.map((n) => n.y + H(n)));
    const w = ref.current.clientWidth,
      h = ref.current.clientHeight - 42;
    const z = Math.max(0.1, Math.min(1, (w - 42) / (right - left), (h - 30) / (bottom - top)));
    set({ z, x: (w - (left + right) * z) / 2, y: (h - (top + bottom) * z) / 2 });
  }
  useLayoutEffect(() => {
    const observer = new ResizeObserver(fit);
    observer.observe(ref.current);
    fit();
    return () => observer.disconnect();
  }, [reset]);
  function zoom(f) {
    const z = Math.max(0.1, Math.min(2, view.z * f));
    const x = ref.current.clientWidth / 2,
      y = ref.current.clientHeight / 2;
    set({ z, x: x + ((view.x - x) * z) / view.z, y: y + ((view.y - y) * z) / view.z });
  }
  function down(e) {
    if (e.button !== 0 || e.target.closest('.flow-tools')) return;
    const edge = e.target.closest('[data-edge]');
    if (edge && !workers) {
      gesture.current = { edge: Number(edge.dataset.edge) };
      return;
    }
    const id = Number(e.target.closest('[data-id]')?.dataset.id);
    const port = e.target.closest('[data-port]');
    gesture.current = {
      x: e.clientX,
      y: e.clientY,
      node: flow.nodes.find((n) => n.id === id),
      port: port ? { id, p: Number(port.dataset.port) } : null,
      view,
    };
    ref.current.setPointerCapture(e.pointerId);
  }
  function drag(e) {
    const g = gesture.current;
    if (!g) return;
    if (g.edge !== undefined) return;
    const x = e.clientX - g.x,
      y = e.clientY - g.y;
    if (!g.moved && Math.hypot(x, y) < 4) return;
    g.moved = true;
    if (g.port) {
      const rect = ref.current.getBoundingClientRect();
      move({
        line: curve(
          outX(g.node, g.port.p),
          g.node.y + H(g.node),
          (e.clientX - rect.left - view.x) / view.z,
          (e.clientY - rect.top - view.y) / view.z,
        ),
      });
    } else if (g.node && !workers) {
      const snap = (v) => Math.round(v / 4) * 4;
      g.position = { ...g.node, x: snap(g.node.x + x / view.z), y: snap(g.node.y + y / view.z) };
      move({ node: g.position });
    } else set({ ...g.view, x: g.view.x + x, y: g.view.y + y });
  }
  function cancel() {
    gesture.current = null;
    move(null);
  }
  function open(id) {
    if (armed) connect(armed, id);
    else edit(id);
  }
  function up(e) {
    const g = gesture.current;
    if (!g) return;
    cancel();
    if (g.edge !== undefined) {
      if (Number(e.target.closest('[data-edge]')?.dataset.edge) === g.edge)
        change({ ...flow, edges: flow.edges.filter((_, j) => j !== g.edge) });
      return;
    }
    if (g.position)
      change({ ...flow, nodes: flow.nodes.map((n) => (n.id === g.node.id ? g.position : n)) });
    else if (g.port) {
      const target = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-id]');
      if (g.moved && target) connect(g.port, Number(target.dataset.id));
      else arm(g.port);
    } else if (!g.moved) {
      if (g.node) open(g.node.id);
      else arm?.(null);
    }
  }
  return (
    <div
      ref={ref}
      className="flow-canvas"
      onPointerDown={down}
      onPointerMove={drag}
      onPointerUp={up}
      onPointerCancel={cancel}
    >
      <div
        className="flow-plane absolute origin-top-left"
        style={{ '--view': 'translate(' + view.x + 'px,' + view.y + 'px) scale(' + view.z + ')' }}
      >
        <svg width="1" height="1" className="absolute overflow-visible fill-none">
          {paths(nodes, flow.edges, workers, moving?.node)}
          {moving?.line && (
            <path
              d={moving.line}
              className="pointer-events-none stroke-ring"
              strokeDasharray="5 4"
            />
          )}
        </svg>
        {nodes.map((n) => (
          <Card
            key={n.id}
            state={workers ? workers.find((w) => w.nodeId === n.id)?.state || 'blocked' : undefined}
            {...{ n, armed, open, send: arm, cmd: flow.cmd }}
          />
        ))}
      </div>
      <div className="flow-tools absolute bottom-3 left-3 flex items-center rounded-xl border bg-card p-1 text-xs shadow-sm">
        <Button variant="ghost" size="icon-sm" aria-label="缩小" onClick={() => zoom(0.8)}>
          <Minus />
        </Button>
        {Math.round(view.z * 100)}%
        <Button variant="ghost" size="icon-sm" aria-label="放大" onClick={() => zoom(1.25)}>
          <Plus />
        </Button>
        <Button variant="ghost" size="icon-sm" aria-label="适应画布" onClick={fit}>
          <Maximize />
        </Button>
      </div>
    </div>
  );
}
