import { RunCanvas } from './flow-canvas';
import { workerStates as states } from './flow-model';
import { BotAvatar } from './bot-avatar';
import { Activity } from './activity';

import { RichText } from './markdown';
import { useState } from 'react';
import { Button } from './hint-button';
import {
  Workflow,
  ChevronRight,
  Network,
  Bot,
  MessagesSquare,
  ShieldCheck,
  GitCommitHorizontal,
  ListOrdered,
  Check,
  LockKeyhole,
  Minus,
  LoaderCircle,
  AlertCircle,
  X,
  Play,
} from 'lucide-react';

const phaseLabels = {
  planning: '规划中',
  running: '协作中',
  waiting: '等待处理',
  review: '核对中',
  done: '已完成',
  paused: '已暂停',
  stopped: '已停止',
  error: '已中断',
};
const icons = {
  done: Check,
  skipped: Minus,
  approval: LockKeyhole,
  error: AlertCircle,
  working: LoaderCircle,
};
const complete = (j) => ['done', 'skipped', 'error'].includes(j.state);
export function RunButton({ busy, progress, resumeRun, locked }) {
  if (!busy && progress?.state === 'paused')
    return (
      <Button variant="secondary" size="sm" disabled={locked} onClick={resumeRun}>
        <Play />
        继续任务
      </Button>
    );
  return null;
}
export function Swarm({ graph, bots, busy, locked, progress, resumeRun, overview, selectMember }) {
  const [history, timeline] = useState(false);
  const [expanded, toggle] = useState(false);
  const [selection, inspect] = useState(null);
  function select(id) {
    if (typeof id === 'number' && selectMember(id)) return;
    inspect(id);
  }
  const { workers, events, manual, review } = graph;
  const fixed = !!graph.flow;
  const title = fixed ? '固定协作 · /' + graph.flow : '蜂群协作';
  const finished = graph.phase === 'done';
  const phase = !finished && progress?.state === 'paused' ? 'paused' : graph.phase;
  const coordinator = {
    id: 'plan',
    name: '协调员',
    task: manual ? '手动指定' : '自动识别',
    state: phase === 'planning' ? 'working' : 'done',
    detail: events.join('\n'),
  };
  const audit = {
    id: 'review',
    name: '核验员',
    task: graph.reviewSkipped ? '结果已保留' : '核对与汇总',
    detail: review,
    state: graph.reviewSkipped
      ? 'skipped'
      : finished
        ? 'done'
        : phase === 'review'
          ? 'working'
          : 'queued',
  };
  const visible =
    fixed && ['paused', 'stopped', 'error'].includes(phase)
      ? workers.map((w) => (complete(w) ? w : { ...w, state: phase }))
      : workers;
  const detail = (fixed ? visible : [...workers, coordinator, audit]).find(
    (j) => j.id === selection,
  );
  const isWorker = typeof detail?.id === 'number';
  const count = workers.filter(complete).length + Number(!fixed && finished);
  function node(job, Icon, root = false) {
    const state =
      !complete(job) && ['paused', 'stopped', 'error'].includes(phase) ? phase : job.state;
    const Mark = icons[state];
    return (
      <div key={job.id} className={'station ' + state + (root ? ' hub' : '')}>
        <button
          className="stationname"
          title={job.task}
          onClick={() => select(job.id)}
          aria-label={job.name + ' · ' + states[state]}
        >
          <span className="emblem">
            <BotAvatar
              bot={!root && bots.find((b) => b.name === job.name)}
              fallback={Icon}
              className="size-6"
            />
            {Mark && (
              <i>
                <Mark />
              </i>
            )}
          </span>
          <span className="min-w-0">
            <b className="truncate">{job.name}</b>
            <small className="truncate">{root ? job.task : states[state] + ' · ' + job.task}</small>
          </span>
        </button>
      </div>
    );
  }
  return (
    <div className="grid min-w-0 gap-1">
      <div className="flex min-w-0 flex-wrap items-center gap-1">
        <Button
          variant="ghost"
          size="sm"
          className="min-w-0 text-xs text-muted-foreground"
          aria-expanded={expanded}
          onClick={() => toggle(!expanded)}
        >
          <ChevronRight className={expanded ? 'rotate-90' : ''} />
          <Workflow />
          <span className="truncate">{title}</span>
          <span>{!fixed && graph.reviewSkipped && finished ? '未核验' : phaseLabels[phase]}</span>
        </Button>
        {!finished && <RunButton {...{ busy, progress, resumeRun, locked }} />}
        {overview}
      </div>
      {expanded && (
        <section className="fleet" aria-label={title}>
          <div className="fleethead flex items-center">
            <Workflow />
            <b className="min-w-0 truncate">{title}</b>
            <output className="progresslabel">
              {!fixed && graph.reviewSkipped && finished ? '未核验' : phaseLabels[phase]}
              {workers.length > 0 && ' · ' + count + '/' + (workers.length + Number(!fixed))}
            </output>
            <div className="controls ml-auto flex items-center">
              <div className="seg flex gap-0.5 bg-muted">
                {[
                  [Network, '关系图', false],
                  [ListOrdered, '时间线', true],
                ].map(([Icon, label, on]) => (
                  <Button
                    key={label}
                    size="icon-xs"
                    title={label}
                    aria-label={label}
                    aria-pressed={history === on && !detail}
                    variant="ghost"
                    className="aria-pressed:bg-background aria-pressed:shadow-xs"
                    onClick={() => {
                      select(null);
                      timeline(on);
                    }}
                  >
                    <Icon />
                  </Button>
                ))}
              </div>
            </div>
          </div>
          {detail ? (
            <div className="details m-2 grid-cols-1 rounded-xl border bg-background p-3">
              <span className="text-xs font-medium text-muted-foreground">{title} · 执行详情</span>
              <div className="flex items-center justify-between">
                <span className="flex min-w-0 items-center gap-2">
                  {isWorker && (!fixed || detail.botId) && (
                    <BotAvatar bot={bots.find((b) => b.name === (detail.botId || detail.name))} />
                  )}
                  <b className="truncate">{detail.name}</b>
                  {fixed && detail.botId && detail.name !== detail.botId && (
                    <small>{detail.botId}</small>
                  )}
                </span>
                <Button
                  size="icon-sm"
                  variant="ghost"
                  title="关闭详情"
                  aria-label="关闭详情"
                  onClick={() => select(null)}
                >
                  <X />
                </Button>
              </div>
              <p>
                {detail.task} · {states[detail.state]}
              </p>
              {!!detail.skills?.length && (
                <small>SKILL · {detail.skills.map((s) => '/' + s).join('　')}</small>
              )}
              {!!detail.activity?.length && <Activity steps={detail.activity} bots={bots} />}
              {detail.detail && (
                <div className="mt-2 border-t pt-3">
                  <RichText text={detail.detail} />
                </div>
              )}
            </div>
          ) : history ? (
            <div className="history p-4">
              {events.map((text, i) => (
                <div key={i} className="flex gap-2">
                  <span>{i + 1}</span>
                  {text}
                </div>
              ))}
            </div>
          ) : fixed ? (
            graph.blueprint ? (
              <div className="flow-run">
                <RunCanvas flow={graph.blueprint} workers={visible} onSelect={select} />
              </div>
            ) : (
              <div className="grid gap-1 p-3">
                {visible.map((w) => (
                  <Button
                    key={w.id}
                    variant="ghost"
                    className="justify-start"
                    onClick={() => select(w.id)}
                  >
                    {w.name} · {states[w.state]}
                  </Button>
                ))}
              </div>
            )
          ) : workers.length ? (
            <div className={workers.length > 2 ? 'map sequence' : 'map'}>
              {node(coordinator, Network, true)}
              <div className="pipeline">
                <div className="branches">
                  {workers.map((j) =>
                    node(
                      j,
                      j.source === 'git'
                        ? GitCommitHorizontal
                        : j.source === 'feishu'
                          ? MessagesSquare
                          : Bot,
                    ),
                  )}
                </div>
              </div>
              {node(audit, ShieldCheck, true)}
            </div>
          ) : (
            <p className="p-4 text-sm text-muted-foreground">协调员正在匹配可用 Bot 与 SKILL…</p>
          )}
        </section>
      )}
    </div>
  );
}
