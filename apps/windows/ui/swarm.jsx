import { BotAvatar } from './bot-avatar';
import { Activity } from './activity';
import { WorkerTasks } from './swarm-tasks';
import { RichText } from './markdown';
import { useState } from 'react';
import { Button } from '@atd/ui/components/button';
import {
  Workflow,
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
const states = {
  done: '已完成',
  skipped: '已跳过',
  approval: '待审批',
  approved: '已授权',
  working: '执行中',
  error: '执行失败',
  queued: '等待中',
  paused: '已暂停',
  stopped: '已停止',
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
export function Swarm({ graph, bots, approval, request, busy, locked, progress, post, resumeRun }) {
  const [history, timeline] = useState(false);
  const [selection, select] = useState(null);
  const [drafts, setDrafts] = useState({});
  const { workers, events, manual, review } = graph;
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
  const detail = [...workers, coordinator, audit].find((j) => j.id === selection);
  const isWorker = typeof detail?.id === 'number';
  const canSteer =
    isWorker &&
    busy &&
    !locked &&
    !approval &&
    progress?.state === 'running' &&
    graph.run === progress.run &&
    ['running', 'review'].includes(phase) &&
    ['queued', 'approved', 'working', 'done'].includes(detail.state);
  const count = workers.filter(complete).length + Number(finished);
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
        {approval && state === 'approval' && (
          <div className="gate flex flex-wrap items-center">
            <p className="mb-1 w-full text-xs leading-5 wrap-anywhere text-muted-foreground">
              {approval}
            </p>
            <Button
              size="xs"
              disabled={busy || locked}
              onClick={() => request('decide', '', { allow: true })}
            >
              {job.detail ? '重试' : '允许一次'}
            </Button>
            <Button size="xs" variant="ghost" disabled={busy} onClick={() => request('decide')}>
              跳过
            </Button>
          </div>
        )}
      </div>
    );
  }
  return (
    <section className="fleet" aria-label="蜂群协作">
      <div className="fleethead flex items-center">
        <Workflow />
        <b>蜂群协作</b>
        <output className="progresslabel">
          {graph.reviewSkipped && finished ? '未核验' : phaseLabels[phase]}
          {workers.length > 0 && ' · ' + count + '/' + (workers.length + 1)}
        </output>
        <div className="controls ml-auto flex items-center">
          {!finished && <RunButton {...{ busy, progress, post, resumeRun, locked }} />}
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
          <span className="text-xs font-medium text-muted-foreground">蜂群协作 · 执行详情</span>
          <div className="flex items-center justify-between">
            <span className="flex min-w-0 items-center gap-2">
              {isWorker && <BotAvatar bot={bots.find((b) => b.name === detail.name)} />}
              <b className="truncate">{detail.name}</b>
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
          {isWorker ? (
            <WorkerTasks
              key={detail.id}
              worker={detail}
              state={
                states[
                  !complete(detail) && ['paused', 'stopped', 'error'].includes(phase)
                    ? phase
                    : detail.state
                ]
              }
              active={canSteer}
              note={drafts[detail.id]}
              setNote={(value) => setDrafts((prior) => ({ ...prior, [detail.id]: value }))}
              progress={progress}
              post={post}
            />
          ) : (
            <p>
              {detail.task} · {states[detail.state]}
            </p>
          )}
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
          {phase === 'waiting' && (
            <Button onClick={() => timeline(false)} variant="secondary" size="sm">
              查看待审批操作
            </Button>
          )}
        </div>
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
  );
}
