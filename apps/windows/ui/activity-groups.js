// A paragraph closes only the actions that preceded it. The current streamed
// answer is a separate Turn, so the final group also covers its leading tools.
export function activityGroups(steps) {
  const groups = [];
  let actions = [];
  steps.forEach((step, index) => {
    if (step.name === 'narration') {
      if (!step.output?.trim()) return;
      groups.push({ actions, paragraph: index });
      actions = [];
    } else if (step.name !== 'member_session') actions.push(step);
  });
  if (actions.length || !groups.length) groups.push({ actions });
  return groups;
}

export const browserActions = {
  tabs: '查看标签页',
  switch: '切换标签页',
  new_window: '打开新窗口',
  new_tab: '打开新标签页',
  close: '关闭标签页',
  snapshot: '查看页面结构',
  read: '读取网页',
  navigate: '打开网页',
  back: '后退',
  forward: '前进',
  reload: '刷新网页',
  click: '点击页面元素',
  hover: '悬停查看',
  drag: '拖动元素',
  fill: '填写内容',
  select: '选择选项',
  key: '按键输入',
  scroll: '滚动页面',
  screenshot: '截取网页',
};

const verbs = {
  grep: '搜索代码',
  find_files: '查找文件',
  list_directory: '查看目录',
  web_search: '搜索网页',
  browser: '操作浏览器',
  run_terminal: '执行命令',
  bash: '执行命令',
  powershell: '执行命令',
  spawn_agent: '委派子代理',
  delegate: '委派子代理',
  code_mode: '运行脚本',
};

// Use recorded outcomes, never the model's prose or the text of a script.
// Batch reads nest their results, while script children are sibling events.
export function summarizeActions(actions, kinds) {
  const calls = actions.flatMap((step) =>
    step.name === 'batch_read' && step.steps?.length ? step.steps : [step],
  );
  const counts = new Map();
  const issues = [];
  let scripts = 0;
  for (const { name, state } of calls) {
    if (name === 'summary' || name === 'member_session') continue;
    if (['error', 'partial', 'stopped', 'skipped'].includes(state)) issues.push({ name, state });
    else if (state === 'done') {
      if (name === 'code_mode' || name === 'code_wait' || name.startsWith('custom_')) {
        scripts++;
        continue;
      }
      const label = verbs[name] ?? kinds[name]?.[0] ?? '调用工具';
      counts.set(label, (counts.get(label) || 0) + 1);
    }
  }
  if (!counts.size && scripts && !issues.length) counts.set(verbs.code_mode, scripts);
  const labels = [...counts.keys()];
  const visible = labels.slice(0, 2);
  if (labels.includes(verbs.browser) && !visible.includes(verbs.browser))
    visible[1] = verbs.browser;
  if (labels.includes(verbs.grep) && !visible.includes(verbs.grep))
    visible[visible[0] === verbs.browser ? 1 : 0] = verbs.grep;
  let title = '',
    compact = '';
  if (visible.length) {
    const total = [...counts.values()].reduce((sum, count) => sum + count, 0);
    compact = '已' + visible.join('并') + (labels.length > 2 ? '等' : '');
    title =
      '已' +
      (labels.length > 2
        ? visible.join('、') + '等 ' + total + ' 项操作'
        : visible
            .map((label) =>
              counts.get(label) > 1 ? label + ' ' + counts.get(label) + ' 次' : label,
            )
            .join(total === 2 ? '并' : '、'));
  }
  if (issues.length) {
    const { name, state } = issues[0];
    const failure = { error: '失败', partial: '部分失败', stopped: '已停止', skipped: '已跳过' };
    const reason =
      issues.length > 1
        ? issues.length + ' 项未完成'
        : (name === 'browser' ? '浏览器操作' : (kinds[name]?.[0] ?? '工具调用')) + failure[state];
    title = [title, reason].filter(Boolean).join(' · ');
    compact = title;
  }
  return title ? { title, compact } : null;
}
