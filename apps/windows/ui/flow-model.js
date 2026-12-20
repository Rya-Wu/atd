import { graphlib } from '@dagrejs/dagre';
import { labels, layoutRows } from './flow-layout';
export const rule = (title, word, id) => ({
  title,
  id,
  logic: 'all',
  tests: [{ source: 'input', op: '包含', value: word }],
});
export function match(n, q, u) {
  let yes = [];
  for (let [i, r] of n.rules.entries()) {
    let hits = r.tests.map((t) => {
      let a = (t.source === 'up' ? u : q).trim().toLowerCase(),
        b = t.value.trim().toLowerCase();
      return t.op === '为空'
        ? !a
        : t.op === '非空'
          ? !!a
          : !b
            ? false
            : t.op === '等于'
              ? a === b
              : t.op === '不含'
                ? !a.includes(b)
                : t.op === '开头是'
                  ? a.startsWith(b)
                  : a.includes(b);
    });
    if (r.logic === 'all' ? hits.every(Boolean) : hits.some(Boolean)) {
      yes.push(i);
      if (n.match === 'first') break;
    }
  }
  return yes.length ? yes : [n.rules.length];
}

export const kinds = {
  start: '会话输入',
  bot: 'Bot',
  join: '汇合',
  if: '条件判断',
  approve: '人工审批',
  end: '交付',
  stop: '终止',
};
export function node(id, type, name = kinds[type], job) {
  const defaults = {
    start: '/team',
    bot: '根据本次需求处理上游资料',
    join: '等待所有已激活分支',
    if: '选择路径',
    approve: '核对正文和目标',
    end: '在当前会话中展示',
    stop: '结束当前分支',
  };
  return {
    id,
    type,
    name,
    job: job ?? defaults[type],
    x: 0,
    y: 0,
    ...(type === 'bot' ? { bot: '', source: '' } : {}),
    ...(type === 'end' ? { send: false } : {}),
    ...(type === 'if'
      ? { rules: [rule('需要复核', '复核', 1)], match: 'first', fallback: '其他情况' }
      : {}),
  };
}

export function template(bots, kind = 'blank') {
  const start = node(1, 'start');
  const flow = { name: '新建协作', cmd: 'team', version: 1, nodes: [start], edges: [] };
  if (kind === 'blank') return flow;
  function role(id, name, job) {
    const bot = bots.find((b) => b.name === name);
    return {
      ...node(id, 'bot', name, job),
      bot: bot?.id ?? '',
      source: id === 2 ? 'git' : id === 3 ? 'feishu' : '',
    };
  }
  flow.nodes.push(
    role(2, '代码助手', '提取 Git 提交并保留编号'),
    role(3, '消息助手', '整理飞书进展与阻塞'),
    role(4, '研发主管', '合并资料，撰写日报'),
  );
  flow.edges.push([1, 2, 0], [1, 3, 0], [2, 4, 0], [3, 4, 0]);
  flow.name = '研发日报';
  flow.cmd = 'report';
  start.job = '/report';
  if (kind === 'simple') {
    flow.nodes.push(node(5, 'end'));
    flow.edges.push([4, 5, 0]);
  } else {
    const branch = node(5, 'if', '选择交付方式');
    branch.rules.push(rule('对外发送', '发送', 2));
    branch.fallback = '仅留草稿';
    flow.nodes.push(
      branch,
      node(6, 'approve', '确认发送'),
      node(7, 'end', '保留草稿'),
      { ...node(8, 'end', '发送日报', ''), send: true },
      role(9, '质量审核员', '核对来源与风险'),
      role(10, '项目助理', '整理为私有草稿'),
      node(11, 'end', '返回复核意见'),
    );
    flow.edges.push(
      [4, 5, 0],
      [5, 9, 0],
      [5, 6, 1],
      [5, 10, 2],
      [9, 11, 0],
      [6, 8, 0],
      [6, 7, 1],
      [10, 7, 0],
    );
  }
  return layoutRows(flow);
}
function acyclic(flow, extra) {
  const graph = new graphlib.Graph();
  for (const [a, b] of extra ? [...flow.edges, extra] : flow.edges)
    graph.setEdge(String(a), String(b));
  return graphlib.alg.isAcyclic(graph);
}
export function exclusive(flow, a, b) {
  return !flow.edges.some(
    ([from, to]) =>
      (to === b && from !== a) ||
      (from === a && to !== b && flow.nodes.find((n) => n.id === to)?.send),
  );
}
export function blocked(flow, a, b, p) {
  const target = flow.nodes.find((n) => n.id === b);
  if (!target || target.type === 'start' || a === b) return '不能连接自身或回到指令入口';
  if (target.send && (flow.nodes.find((n) => n.id === a).type !== 'approve' || p !== 0))
    return '外发必须直接连接审批的允许出口';
  if (target.send && !exclusive(flow, a, b)) return '每次外发需要独立的审批节点';
  if (!acyclic(flow, [a, b])) return '无法连接，会形成环';
}
export function check(flow, bots) {
  if (!flow.name.trim() || !/^[a-z一-龥][a-z0-9一-龥_-]{0,23}$/.test(flow.cmd))
    return '请填写名称和有效指令';
  if (!acyclic(flow)) return '检测到循环依赖';
  if (flow.edges.length > 256) return '最多 256 条连接';

  for (const n of flow.nodes) {
    const ins = flow.edges.filter((e) => e[1] === n.id);
    const outs = flow.edges.filter((e) => e[0] === n.id);
    if (n.type === 'bot' && !bots.some((b) => b.id === n.bot)) return n.name + ' 需要指定 Bot';
    if (n.send && !/^oc_[a-zA-Z0-9_-]+$/.test(n.job)) return n.name + ' 需要填写飞书群 ID';
    if (!n.name.trim() || !n.job.trim()) return '请补全节点设置';
    if (n.type !== 'start' && !ins.length) return n.name + ' 缺少输入';
    if (n.type === 'join' && new Set(ins.map((e) => e[0])).size < 2)
      return n.name + ' 至少需要两路输入';
    if (n.send && ins.length !== 1) return '每次外发需要独立的审批节点';

    if (n.send && ins.some(([a, , p]) => blocked(flow, a, n.id, p)))
      return '外发必须直接连接审批的允许出口';
    for (const [p, label] of labels(n).entries())
      if (!outs.some((e) => e[2] === p))
        return n.name + ' 需要连接' + (label ? '「' + label + '」' : '下游');
  }
  if (!flow.nodes.some((n) => n.type === 'bot')) return '请添加 Bot';
  return '';
}

export const workerStates = {
  blocked: '等待上游',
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
