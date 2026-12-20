import { useState } from 'react';
import {
  ArrowLeft,
  Unlink,
  Terminal,
  Plus,
  Network,
  Split,
  PanelsTopLeft,
  Undo2,
  Redo2,
  Play,
  CheckCircle2,
  Pencil,
} from 'lucide-react';
import { Dialog, DialogContent, DialogTitle } from '@atd/ui/components/dialog';
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuItem,
} from '@atd/ui/components/dropdown-menu';
import { Button } from './hint-button';
import { FlowNode } from './flow-node';
import { Canvas } from './flow-canvas';
import { labels, layoutRows, W } from './flow-layout';
import { blocked, check, template, node, kinds } from './flow-model';

function Menu({ icon: Icon, title, choices, choose }) {
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button size="sm" variant="ghost">
          <Icon />
          {title}
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        {Object.entries(choices).map(([k, v]) => (
          <DropdownMenuItem key={k} onSelect={() => choose(k)}>
            {v}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

export function FlowEditor({ bots, initial, onSave, onClose, busy, error: saveError }) {
  const [flow, setFlow] = useState(() => initial || template(bots));
  const [past, history] = useState([]),
    [future, redo] = useState([]);
  const [selected, edit] = useState(null),
    [armed, setArm] = useState(null);
  const [error, warn] = useState(''),
    [reset, fit] = useState(0);
  const [discard, confirmDiscard] = useState(false);
  const start = flow.nodes.find((n) => n.type === 'start');
  const problem = check(flow, bots);
  function arm(value) {
    setArm(value);
    warn('');
  }
  function show(f, resize) {
    edit(null);
    arm(null);
    setFlow(f);
    if (resize) fit((x) => x + 1);
  }
  function change(f, resize = false) {
    history([...past.slice(-39), flow]);
    redo([]);
    show(f, resize);
  }
  function add(type) {
    if (flow.nodes.length >= 32) return warn('最多 32 个节点');
    const n = node(1 + Math.max(...flow.nodes.map((x) => x.id)), type);
    if (type === 'bot' && bots.length === 1) {
      n.bot = bots[0].id;
      n.name = bots[0].name;
    }
    const first = flow.nodes.length === 1 ? { id: start.id, p: 0 } : null;
    const source = armed || first;
    const prev = flow.nodes.find((x) => x.id === source?.id);
    n.x = prev ? prev.x : Math.max(...flow.nodes.map((x) => x.x + W(x) / 2)) + W(n) / 2 + 24;
    n.y = prev ? prev.y + 150 : 0;
    while (
      flow.nodes.some(
        (x) => Math.abs(x.x - n.x) < (W(x) + W(n)) / 2 + 16 && Math.abs(x.y - n.y) < 115,
      )
    )
      n.x += 216;
    const edges = source ? [...flow.edges, [source.id, n.id, source.p]] : flow.edges;
    change({ ...flow, nodes: [...flow.nodes, n], edges }, true);
    edit(n.id);
  }
  function connect({ id, p }, b) {
    const reason = blocked(flow, id, b, p);
    if (reason) {
      warn(reason);
      setArm(null);
      return;
    }
    if (flow.edges.some((e) => e[0] === id && e[1] === b && e[2] === p)) {
      arm(null);
      return;
    }
    change({ ...flow, edges: [...flow.edges, [id, b, p]] });
  }
  function close() {
    if (past.length) confirmDiscard(true);
    else onClose();
  }
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v) close();
      }}
    >
      <DialogContent
        showCloseButton={false}
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          e.currentTarget.focus();
        }}
        className="top-0 left-0 flex h-dvh max-h-dvh w-screen max-w-none translate-x-0 translate-y-0 flex-col gap-0 rounded-none bg-background p-0"
        onEscapeKeyDown={(e) => {
          if (armed) {
            e.preventDefault();
            arm(null);
          }
        }}
      >
        <header className="flex flex-wrap items-center gap-2 border-b p-3">
          <Button variant="ghost" size="icon-sm" aria-label="返回" onClick={close}>
            <ArrowLeft />
          </Button>
          <DialogTitle className="min-w-0 truncate text-base">{flow.name}</DialogTitle>
          <Button
            variant="secondary"
            className="min-w-0 text-ring"
            size="sm"
            onClick={() => edit(start.id)}
          >
            <Terminal />
            <span className="truncate">/{flow.cmd}</span>
            <Pencil />
          </Button>
          <Button
            className="ml-auto"
            disabled={busy}
            size="sm"
            onClick={() => {
              if (problem) warn(problem);
              else onSave(flow);
            }}
          >
            <Play />
            保存并试用
          </Button>
        </header>
        <div className="flex flex-wrap items-center gap-1 border-b p-2">
          <Menu
            icon={Plus}
            title="添加节点"
            choices={Object.fromEntries(Object.entries(kinds).slice(1))}
            choose={add}
          />
          <Button
            variant="ghost"
            size="sm"
            onClick={() => change(layoutRows(structuredClone(flow)), true)}
          >
            <Network />
            自动布局
          </Button>
          <Button
            variant="ghost"
            size="sm"
            className="text-ring"
            onClick={() => {
              const branch = flow.nodes.find((n) => n.type === 'if');
              if (branch) edit(branch.id);
              else add('if');
            }}
          >
            <Split />
            分支规则
          </Button>
          <Menu
            icon={PanelsTopLeft}
            title="模板"
            choices={{ blank: '空白画布', simple: '并行汇总', report: '研发日报 · 多路审批' }}
            choose={(k) => change(template(bots, k), true)}
          />
          {flow.edges.length > 0 && (
            <Menu
              icon={Unlink}
              title="断开"
              choices={Object.fromEntries(
                flow.edges.map(([a, b, p], i) => {
                  const from = flow.nodes.find((n) => n.id === a);
                  return [
                    i,
                    from.name +
                      ' ' +
                      labels(from)[p] +
                      ' → ' +
                      flow.nodes.find((n) => n.id === b).name,
                  ];
                }),
              )}
              choose={(i) =>
                change({ ...flow, edges: flow.edges.filter((_, j) => j !== Number(i)) })
              }
            />
          )}
          <Button
            className="ml-auto"
            variant="ghost"
            size="icon-sm"
            aria-label="撤销"
            disabled={!past.length}
            onClick={() => {
              redo([...future, flow]);
              history(past.slice(0, -1));
              show(past.at(-1), true);
            }}
          >
            <Undo2 />
          </Button>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label="重做"
            disabled={!future.length}
            onClick={() => {
              history([...past, flow]);
              redo(future.slice(0, -1));
              show(future.at(-1), true);
            }}
          >
            <Redo2 />
          </Button>
        </div>
        <Canvas {...{ flow, change, edit, armed, arm, connect, reset }} />
        <footer className="flex flex-wrap items-center gap-2 border-t px-4 py-3 text-xs text-muted-foreground">
          <output className={error || saveError ? 'text-destructive' : 'flex items-center gap-1'}>
            {error ||
              saveError ||
              (armed
                ? '请选择下游节点，或添加节点'
                : problem || (
                    <>
                      <CheckCircle2 size={14} />
                      无环 · 连接完整
                    </>
                  ))}
          </output>
          <span className="ml-auto">
            {flow.nodes.length} 个节点 · {flow.edges.length} 条连接
          </span>
          <span className="hidden lg:inline">拖动节点或画布 · 底部圆点连线 · 点击连线移除</span>
        </footer>
        {selected !== null && (
          <FlowNode
            flow={flow}
            bots={bots}
            id={selected}
            apply={(f) => change(f, true)}
            close={() => edit(null)}
          />
        )}
        {discard && (
          <Dialog open onOpenChange={confirmDiscard}>
            <DialogContent>
              <DialogTitle>放弃尚未保存的编排？</DialogTitle>
              <div className="flex justify-end gap-2">
                <Button variant="outline" onClick={() => confirmDiscard(false)}>
                  继续编辑
                </Button>
                <Button variant="destructive" onClick={onClose}>
                  放弃更改
                </Button>
              </div>
            </DialogContent>
          </Dialog>
        )}
      </DialogContent>
    </Dialog>
  );
}
