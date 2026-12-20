import { useState } from 'react';
import { ArrowUp, ArrowDown, Plus, X, ChevronDown } from 'lucide-react';
import { Input } from '@atd/ui/components/input';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  DropdownMenuCheckboxItem,
} from '@atd/ui/components/dropdown-menu';
import { Button } from './hint-button';
import { labels } from './flow-layout';
import { match, blocked, rule } from './flow-model';

export function Choice({ label, options, value, onChange }) {
  return (
    <select
      aria-label={label}
      className="h-8 min-w-0 rounded-lg border bg-background px-2 text-xs"
      value={value}
      onChange={(e) => onChange(e.target.value)}
    >
      {Object.entries(options).map(([key, v]) => (
        <option value={key} key={key}>
          {v}
        </option>
      ))}
    </select>
  );
}

function Destinations({ flow, node, port, update }) {
  const ids = flow.edges.filter(([a, , p]) => a === node.id && p === port).map((e) => e[1]);
  const options = flow.nodes.filter((n) => !blocked(flow, node.id, n.id, port));
  const text = options
    .filter((n) => ids.includes(n.id))
    .map((n) => n.name)
    .join('、');
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="outline" size="sm" className="max-w-44">
          <span className="truncate">{text || '选择下游'}</span>
          <ChevronDown />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent>
        {!options.length && <p className="p-2 text-xs">请先在画布添加下游节点</p>}
        {options.map((n) => (
          <DropdownMenuCheckboxItem
            key={n.id}
            checked={ids.includes(n.id)}
            onSelect={(e) => e.preventDefault()}
            onCheckedChange={(checked) =>
              update((d, f) => {
                if (checked) f.edges.push([d.id, n.id, port]);
                else
                  f.edges = f.edges.filter(([a, b, p]) => a !== d.id || b !== n.id || p !== port);
              })
            }
          >
            {n.name} · #{n.id}
          </DropdownMenuCheckboxItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

const ops = ['包含', '不含', '等于', '开头是', '为空', '非空'];
export function Rules({ flow, node, update }) {
  const [query, setQuery] = useState('复核后发送');
  const [up, setUp] = useState('');
  const values = labels(node);
  const targets = (p) => <Destinations {...{ flow, node, update }} port={p} />;
  // Preserve destinations by stable rule identity when indices change.
  function changeRules(action) {
    update((d, f) => {
      const before = [...d.rules, null];
      action(d.rules);
      f.edges = f.edges.filter((e) => {
        if (e[0] !== d.id) return true;
        const previous = before[e[2]];
        e[2] = previous ? d.rules.indexOf(previous) : d.rules.length;
        return e[2] >= 0;
      });
    });
  }
  function move(i, j) {
    changeRules((list) => list.splice(j, 0, ...list.splice(i, 1)));
  }
  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <Input
          aria-label="条件节点名称"
          className="min-w-32 flex-1"
          value={node.name}
          maxLength={30}
          onChange={(e) => update((d) => (d.name = e.target.value))}
        />
        <Choice
          label="匹配模式"
          options={{ first: '首个命中', all: '多路并行' }}
          value={node.match}
          onChange={(v) => update((d) => (d.match = v))}
        />
      </div>
      <p className="text-xs text-muted-foreground">
        {node.match === 'first'
          ? '从上到下判断，命中即停止。调整优先级会保留原来的出口位置和连线。'
          : '独立判断每条规则，同时执行所有命中路径。'}
      </p>
      {node.rules.map((r, i) => {
        const edit = (action) => update((d) => action(d.rules[i]));
        return (
          <div key={r.id} className="grid gap-2 rounded-xl border bg-background p-3">
            <div className="flex flex-wrap items-center gap-1">
              <span className="rounded-md bg-ring/10 px-2 py-1 text-xs text-ring">{i + 1}</span>
              <Input
                aria-label="分支名称"
                className="min-w-28 flex-1"
                value={r.title}
                maxLength={12}
                onChange={(e) => edit((x) => (x.title = e.target.value))}
              />
              <Choice
                label="条件组合"
                options={{ all: '全部满足', any: '任一满足' }}
                value={r.logic}
                onChange={(v) => edit((x) => (x.logic = v))}
              />
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label="上移分支"
                disabled={!i}
                onClick={() => move(i, i - 1)}
              >
                <ArrowUp />
              </Button>
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label="下移分支"
                disabled={i === node.rules.length - 1}
                onClick={() => move(i, i + 1)}
              >
                <ArrowDown />
              </Button>
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label="删除分支"
                disabled={node.rules.length === 1}
                onClick={() => changeRules((list) => list.splice(i, 1))}
              >
                <X />
              </Button>
            </div>
            {r.tests.map((t, j) => {
              const change = (k, v) => edit((x) => (x.tests[j][k] = v));
              return (
                <div className="flex flex-wrap items-center gap-1" key={j}>
                  <Choice
                    label="判断来源"
                    options={{ input: '会话需求', up: '上游结果' }}
                    value={t.source}
                    onChange={(v) => change('source', v)}
                  />
                  <Choice
                    label="运算符"
                    options={Object.fromEntries(ops.map((o) => [o, o]))}
                    value={t.op}
                    onChange={(v) => change('op', v)}
                  />
                  {!['为空', '非空'].includes(t.op) && (
                    <Input
                      className="min-w-24 flex-1"
                      aria-label="比较值"
                      placeholder="输入比较值"
                      maxLength={120}
                      value={t.value}
                      onChange={(e) => change('value', e.target.value)}
                    />
                  )}
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label="删除条件"
                    disabled={r.tests.length === 1}
                    onClick={() => edit((x) => x.tests.splice(j, 1))}
                  >
                    <X />
                  </Button>
                </div>
              );
            })}
            <div className="flex flex-wrap items-center justify-between">
              <Button
                size="sm"
                variant="ghost"
                disabled={r.tests.length >= 8}
                onClick={() => edit((x) => x.tests.push(rule('', '', 0).tests[0]))}
              >
                <Plus />
                条件
              </Button>
              {targets(i)}
            </div>
          </div>
        );
      })}
      <Button
        variant="outline"
        disabled={node.rules.length >= 8}
        onClick={() =>
          changeRules((list) =>
            list.push(
              rule('分支 ' + (list.length + 1), '', 1 + Math.max(...list.map((r) => r.id))),
            ),
          )
        }
      >
        <Plus />
        添加分支
      </Button>
      <div className="flex flex-wrap items-center gap-2">
        否则
        <Input
          className="min-w-24 flex-1"
          aria-label="默认分支名称"
          maxLength={12}
          value={node.fallback}
          onChange={(e) => update((d) => (d.fallback = e.target.value))}
        />
        {targets(node.rules.length)}
      </div>
      <section className="grid gap-2 rounded-xl bg-ring/5 p-3">
        <div className="flex flex-wrap items-center gap-2">
          <b>试算路径</b>
          {match(node, query, up).map((p) => (
            <span key={p} className="rounded-md bg-ring/10 px-2 py-1 text-xs text-ring">
              {values[p]}
            </span>
          ))}
        </div>
        <Input
          aria-label="试算会话需求"
          placeholder="会话需求"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        {node.rules.some((r) => r.tests.some((t) => t.source === 'up')) && (
          <Input
            aria-label="试算上游结果"
            placeholder="上游结果"
            value={up}
            onChange={(e) => setUp(e.target.value)}
          />
        )}
      </section>
    </>
  );
}
