import { workerStates } from './flow-model';
import { useState } from 'react';
import { Badge } from '@atd/ui/components/badge';
import { Button } from './hint-button';
import { BotAvatar } from './bot-avatar';
import { ArrowUpRight, GitFork, Plus, Pencil, Trash2, Activity, Play } from 'lucide-react';

function assignments(tasks, name) {
  return Object.entries(tasks).flatMap(([id, t]) => {
    const workers =
      t.workers?.filter(
        (w) => w.botId === name && !['done', 'skipped', 'error'].includes(w.state),
      ) || [];
    if (!workers.length && t.bot === name)
      workers.push({ state: t.pending ? 'approval' : 'working', task: t.task });
    return workers.length ? [{ ...t, id, workers }] : [];
  });
}
export function BotWork({
  bots,
  tasks,
  visit,
  flows,
  busy,
  manage,
  editFlow,
  insertFlow,
  children,
}) {
  const [tab, setTab] = useState(busy ? '执行中' : '我的 Bot');
  const people = bots
    .map((bot) => ({ bot, jobs: assignments(tasks, bot.id) }))
    .filter((x) => x.jobs.length);
  return (
    <>
      <div className="flex flex-wrap gap-1 rounded-xl bg-muted p-1">
        {['我的 Bot', '执行中', '协作编排'].map((t) => (
          <Button
            key={t}
            size="sm"
            variant="ghost"
            aria-pressed={t === tab}
            onClick={() => setTab(t)}
            className="flex-1 aria-pressed:bg-background aria-pressed:shadow-xs"
          >
            {t}
            {t === '执行中' && people.length > 0 ? ' · ' + people.length : ''}
          </Button>
        ))}
      </div>
      {tab === '我的 Bot' ? (
        children
      ) : tab === '执行中' ? (
        <>
          {!people.length && (
            <p className="py-8 text-center text-sm text-muted-foreground">
              当前没有 Bot 在执行任务
            </p>
          )}
          {people.map(({ bot, jobs }) => (
            <section className="grid gap-2" key={bot.id}>
              <h3 className="flex items-center gap-2 text-sm font-semibold">
                <BotAvatar bot={bot} />
                {bot.name}
                <span className="text-xs font-normal text-muted-foreground">
                  {jobs.length} 个会话
                </span>
              </h3>
              {jobs.map((j) => (
                <button
                  key={j.id}
                  onClick={() => visit(j.id)}
                  className="grid min-w-0 gap-2 rounded-xl border p-3 text-left hover:bg-muted"
                >
                  <span className="flex items-center gap-2 text-sm font-medium">
                    <span className="truncate">{j.title || j.task || '当前对话'}</span>
                    <ArrowUpRight className="ml-auto size-4 shrink-0" />
                  </span>
                  {j.workers.map((w, i) => (
                    <span className="flex items-center gap-2 text-xs" key={i}>
                      <Badge variant="status" tone={j.pending ? 'amber' : 'blue'}>
                        {j.pending ? '待审批' : workerStates[w.state] || w.state}
                      </Badge>
                      <span className="line-clamp-2 min-w-0 wrap-anywhere">
                        {w.task || '处理会话请求'}
                      </span>
                    </span>
                  ))}
                  {!!j.flow && (
                    <span className="flex items-center gap-1 text-xs text-muted-foreground">
                      <Activity className="size-3" />/{j.flow} · {j.workersDone}/{j.total}{' '}
                      个节点已处理
                    </span>
                  )}
                </button>
              ))}
            </section>
          ))}
        </>
      ) : (
        <>
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-sm font-semibold">固定协作指令</h3>
            <Button size="sm" disabled={busy} onClick={() => editFlow(null)}>
              <Plus />
              新建协作
            </Button>
          </div>
          <p className="text-xs leading-5 text-muted-foreground">
            在画布中指定 Bot 和执行条件，保存后在会话输入 / 选择协作。Git
            和飞书来源需先在自动化中绑定对应 Bot。
          </p>
          {flows.map((f) => (
            <div className="flex items-center gap-1 rounded-xl border p-3" key={f.cmd}>
              <GitFork className="mr-1 size-4 shrink-0 text-muted-foreground" />
              <div className="grid min-w-0 flex-1 gap-1">
                <b className="truncate text-sm">{f.name}</b>
                <span className="truncate text-xs text-muted-foreground">
                  /{f.cmd} · {f.nodes.length} 个节点
                </span>
              </div>
              <Button variant="secondary" disabled={busy} size="sm" onClick={() => insertFlow(f)}>
                <Play />
                使用
              </Button>
              <Button
                size="icon-sm"
                variant="ghost"
                title="编辑协作"
                aria-label={'编辑 ' + f.name}
                disabled={busy}
                onClick={() => editFlow(f)}
              >
                <Pencil />
              </Button>
              <Button
                size="icon-sm"
                variant="ghost"
                title="删除协作"
                aria-label={'删除 ' + f.name}
                disabled={busy}
                onClick={() => manage('flow remove ' + f.cmd)}
              >
                <Trash2 />
              </Button>
            </div>
          ))}
        </>
      )}
    </>
  );
}
