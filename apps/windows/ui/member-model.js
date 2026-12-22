import { argsOf } from './activity-state';
import { workerStates } from './flow-model';

const text = (value) => (typeof value === 'string' ? value : '');
const activityLabels = {
  read_file: '读取文件',
  list_directory: '查看目录',
  grep: '搜索文件内容',
  find_files: '查找文件',
  spawn_agent: '分派子代理',
  delegate: '分派子代理',
  web_search: '搜索网页',
  run_terminal: '执行命令',
  bash: '执行命令',
  powershell: '执行命令',
  write_file: '写入文件',
  edit_file: '编辑文件',
};
const terminal = ['done', 'error', 'skipped', 'stopped'];
export function memberState(member) {
  return member.retry ? '待重试' : workerStates[member.state] || '等待中';
}
function normalize(worker, key, bot, graph) {
  const activity = worker.activity || [];
  const tasks = worker.tasks?.length
    ? worker.tasks
    : [
        ...activity
          .filter((s) => s.name !== 'summary')
          .map((s) => ({
            text: activityLabels[s.name] || s.name,
            done: s.state === 'done',
            state: s.state,
            summary:
              typeof s.output === 'string' && !s.output.startsWith('data:')
                ? s.output.slice(0, 96)
                : '',
          })),
        { text: worker.task, done: worker.state === 'done' },
      ];
  const count = tasks.filter((t) => t.done).length;
  const current = tasks.findIndex((t) => !t.done && !terminal.includes(t.state));
  const state =
    !terminal.includes(worker.state) && ['paused', 'stopped', 'error'].includes(graph?.phase)
      ? graph.phase
      : worker.state;
  const history = worker.history?.length
    ? worker.history
    : [
        { kind: 'assignment', role: 'user', text: worker.task },
        ...(worker.guidance ? [{ kind: 'guidance', role: 'user', text: worker.guidance }] : []),
        ...(worker.detail
          ? [
              {
                kind: state === 'error' ? 'error' : 'reply',
                role: 'assistant',
                text: worker.detail,
              },
            ]
          : []),
      ];
  return { ...worker, key, bot, activity, tasks, count, current, state, history, graph };
}
function child(step, bots) {
  const args = argsOf(step);
  const role = text(args.role) || '子代理';
  const session = step.steps?.find((s) => s.name === 'member_session');
  let data;
  if (session) {
    try {
      data = JSON.parse(session.output);
    } catch {
      data = null;
    }
  }
  const worker = {
    id: 'call:' + step.id,
    history: data?.history,
    revision: data?.revision,
    canSteer:
      !!step.id &&
      step.state === 'working' &&
      session?.state === 'working' &&
      Number.isInteger(data?.revision),

    name: role,
    task: text(args.task) || text(args.question) || '独立任务',
    activity: step.steps?.filter((s) => s.name !== 'member_session'),
    state: step.state === 'waiting' ? 'approval' : step.state,
    detail: step.output,
  };
  const bot = step.name === 'spawn_agent' ? bots.find((b) => b.name === role)?.name : '';
  return normalize(
    worker,
    step.id ? 'call:' + (session?.input ? session.input + ':' : '') + step.id : '',
    bot,
    session ? { run: session.input } : undefined,
  );
}

// A graph can be interleaved with tool calls. Aggregate once per turn without
// counting coordinator, approval, join or delivery nodes as actual workers.
export function memberTurns(lines, bots, runningBot, progress, active) {
  const result = new Map();
  let index = -1,
    members = new Map();
  let start = 0;
  lines.forEach((line, i) => {
    if (line.role === 'user') start = i;
    if (line.graph) {
      const graph = line.graph;
      index = i;
      for (const worker of graph.workers) {
        if (worker.kind && worker.kind !== 'bot') continue;
        const bot =
          worker.botId ??
          (!('botId' in worker) ? bots.find((b) => b.name === worker.name)?.name : '');
        const key = graph.id ? 'graph:' + graph.id + ':' + worker.id : '';
        members.set(key || 'legacy:' + i + ':' + worker.id, normalize(worker, key, bot, graph));
      }
    }
    if (line.steps) {
      if (index < 0) index = i;
      line.steps.forEach((step, j) => {
        if (!['spawn_agent', 'delegate'].includes(step.name)) return;
        const member = child(step, bots);
        members.set(member.key || 'legacy:' + i + ':' + j, member);
      });
    }
    if (i === lines.length - 1 || lines[i + 1].role === 'user') {
      const turn = lines.slice(start, i + 1);
      const live = active && i === lines.length - 1;
      const answer = turn.findLast(
        (x) => x.role === 'assistant' || x.streaming || (!x.role && x.text),
      );
      const name = live ? runningBot || answer?.name : answer?.name;
      if (
        name &&
        bots.some((b) => b.name === name) &&
        !turn.some((x) => x.graph) &&
        turn[0]?.role === 'user'
      ) {
        if (index < 0) index = i;
        const key = 'call:main:' + name;
        const worker = {
          name,
          main: true,
          task: turn[0].text || '当前会话',
          detail: answer?.text,
          state: line.stopped ? 'stopped' : live ? 'working' : answer ? 'done' : 'stopped',
          activity: turn.flatMap((x) => x.steps || []),
          canSteer:
            live &&
            runningBot === name &&
            !turn.some((x) =>
              x.steps?.some(
                (s) => ['spawn_agent', 'delegate'].includes(s.name) && s.state === 'working',
              ),
            ),
        };
        members.set(
          key + ':' + (turn[0].at || start) + ':' + start,
          normalize(worker, key, name, { run: live ? progress?.run : null }),
        );
      }
      start = i + 1;
      if (members.size)
        result.set(
          index,
          Array.from(members, ([id, m]) => ({ ...m, idKey: id })),
        );
      members = new Map();
      index = -1;
    }
  });
  return result;
}

export function contextFor(member) {
  return [
    ...member.history.map((x) => x.role + ' · ' + x.text),
    ...member.activity.map((s) => s.name + ' · ' + s.state + ' ' + (s.output || '').slice(0, 800)),
  ]
    .filter(Boolean)
    .join('\n')
    .slice(0, 120000);
}
