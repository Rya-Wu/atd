import { useState, useRef, useEffect } from 'react';
import { Button } from '@atd/ui/components/button';
import { Input } from '@atd/ui/components/input';
import { Textarea } from '@atd/ui/components/textarea';
import {
  Item,
  ItemGroup,
  ItemContent,
  ItemTitle,
  ItemDescription,
  ItemActions,
} from '@atd/ui/components/item';
import { Plus, Clock3, RefreshCw } from 'lucide-react';

const triggers = {
  git: 'Git 提交日报',
  feishu: '飞书群消息',
  daily: '每天',
  weekday: '工作日',
  every: '固定间隔',
  idle: '电脑空闲',
  watch: '目录变化',
  after: '对话完成后',
};
const emptyDraft = { kind: 'daily', param: '09:00', bot: null, prompt: '' };

function when({ kind, param, source, time, mentions_only, weekdays }) {
  if (kind === 'git') return 'Git · ' + source + (weekdays ? ' · 工作日 ' : ' · 每天 ') + time;
  if (kind === 'feishu')
    return '飞书 · 每 2 分钟 · ' + param + (mentions_only ? ' · 仅 @ 机器人' : ' · 全部文本');
  if (kind === 'every') return '每隔 ' + param + ' 分钟';
  if (kind === 'idle') return '空闲 ' + param + ' 分钟后';
  return [triggers[kind], param].filter(Boolean).join(' ');
}

function timestamp(date) {
  return date.toLocaleString('zh-CN', {
    month: 'numeric',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  });
}
function nextRun({ kind, param, started, time, weekdays }) {
  if (kind === 'git')
    return nextRun({ kind: weekdays ? 'weekday' : 'daily', param: time, started });
  if (kind === 'feishu') return nextRun({ kind: 'every', param: '2', started });
  const now = new Date();
  if (kind === 'every') {
    const interval = Number(param) * 60000;
    const elapsed = Math.max(0, now.getTime() - started * 1000);
    return new Date(now.getTime() + interval - (elapsed % interval));
  }
  if (kind !== 'daily' && kind !== 'weekday') return null;
  const next = new Date(now);
  const [hour, minute] = param.split(':').map(Number);
  next.setHours(hour, minute, 0, 0);
  if (next <= now) next.setDate(next.getDate() + 1);
  if (kind === 'weekday') {
    while ([0, 6].includes(next.getDay())) next.setDate(next.getDate() + 1);
  }
  return next;
}

function RuleList({ rules, busy, edit, send }) {
  const [removing, remove] = useState('');
  return (
    <ItemGroup>
      {rules.map((rule) => {
        const { id, problem, paused, bot, prompt, connection, outcome, lastAt } = rule;
        const next = !problem && !paused && nextRun(rule);
        const status =
          { completed: '完成', failed: '失败', interrupted: '中断' }[outcome] || '请查看历史';
        return (
          <Item key={id} asChild size="sm" variant="outline">
            <li>
              <ItemContent className="basis-full">
                <div className="flex min-w-0 items-center justify-between gap-2">
                  <ItemTitle>{when(rule)}</ItemTitle>
                  <span
                    className={
                      'shrink-0 text-xs ' +
                      (problem
                        ? 'text-status-amber'
                        : paused
                          ? 'text-muted-foreground'
                          : 'text-status-green')
                    }
                  >
                    {problem ? '需处理' : paused ? '已暂停' : '已启用'}
                  </span>
                </div>
                <ItemDescription>{prompt}</ItemDescription>
                <p className="truncate text-xs text-muted-foreground">
                  {bot || '默认模型'} · {connection}
                </p>
                {problem && <p className="text-xs text-status-amber">{problem}</p>}
                {next && (
                  <p className="text-xs text-muted-foreground">预计下次 {timestamp(next)}</p>
                )}
                {lastAt && (
                  <p className="text-xs text-muted-foreground">
                    上次 {timestamp(new Date(lastAt * 1000))} · {status}
                  </p>
                )}
              </ItemContent>
              <ItemActions className="w-full flex-wrap justify-end gap-1">
                {removing === id ? (
                  <>
                    <span className="mr-auto text-xs">删除此任务？</span>
                    <Button size="sm" variant="ghost" disabled={busy} onClick={() => remove('')}>
                      取消
                    </Button>
                    <Button
                      size="sm"
                      variant="destructive"
                      disabled={busy}
                      onClick={() => send({ op: 'remove', id }, () => remove(''))}
                    >
                      确认删除
                    </Button>
                  </>
                ) : (
                  <>
                    <Button
                      size="sm"
                      variant="ghost"
                      disabled={busy}
                      className="mr-auto text-destructive"
                      onClick={() => remove(id)}
                    >
                      删除
                    </Button>
                    {!paused && (
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={busy}
                        onClick={() => send({ op: 'pause', id })}
                      >
                        暂停
                      </Button>
                    )}
                    <Button size="sm" variant="outline" disabled={busy} onClick={() => edit(rule)}>
                      {paused ? '编辑并恢复' : '编辑'}
                    </Button>
                  </>
                )}
              </ItemActions>
            </li>
          </Item>
        );
      })}
    </ItemGroup>
  );
}

function Review({ preview, previous, secret, setSecret }) {
  const heading = useRef(null);
  useEffect(() => {
    heading.current?.focus();
  }, []);
  return (
    <section className="grid gap-2 rounded-2xl bg-muted p-3 text-xs leading-5 wrap-anywhere">
      <h3 ref={heading} tabIndex={-1} className="flex items-center gap-1.5 text-sm font-medium">
        <Clock3 className="size-4" />
        核对任务和授权范围
      </h3>
      {previous && (
        <p className="text-status-amber">
          将替换原任务「{when(previous)} · {previous.connection} · {previous.prompt}」
        </p>
      )}
      <div>
        <p>
          {when(preview)} · {preview.bot || '默认模型'}
        </p>
        <p>
          {preview.connection} · {preview.model}
        </p>
        <p className="text-muted-foreground">{preview.url}</p>
        {preview.kind === 'git' && <p className="wrap-anywhere">仓库 · {preview.param}</p>}
        {preview.kind === 'feishu' && <p>飞书应用 · {preview.source}</p>}
        {['git', 'feishu'].includes(preview.kind) ? (
          <div className="mt-2 grid gap-2">
            <p>
              仅在 Atd 运行时，将启用后收集到的新记录交给以上模型生成草稿。此 Bot
              参与蜂群时也可读取同一来源最近 24 小时内的已授权记录。不会代发消息。
            </p>
            {preview.kind === 'feishu' && (
              <label htmlFor="feishu-app-secret" className="grid gap-1 font-medium">
                飞书 App Secret
                <Input
                  id="feishu-app-secret"
                  type="password"
                  autoComplete="off"
                  value={secret}
                  onChange={(e) => setSecret(e.target.value)}
                />
                <span className="font-normal text-muted-foreground">
                  确认时向飞书验证，仅保存在本机 Windows 凭据管理器。不会发给模型。
                </span>
              </label>
            )}
          </div>
        ) : (
          <p className="text-muted-foreground">
            仅发送以下指令，不读取文件、对话或记忆，不调用工具。
          </p>
        )}
      </div>
      {preview.instructions && (
        <div>
          <p className="font-medium">Bot 角色与 SKILL 指令</p>
          <p className="whitespace-pre-wrap">{preview.instructions}</p>
        </div>
      )}
      <div>
        <p className="font-medium">实际发送内容</p>
        <p className="whitespace-pre-wrap">{preview.prompt}</p>
      </div>
    </section>
  );
}

export function Automation({ request, listing, bots, busy, fieldClass, Choice }) {
  const [secret, setSecret] = useState('');
  const [editing, setEditing] = useState(false);
  const [origin, setOrigin] = useState('');
  const [draft, setDraft] = useState(emptyDraft);
  const [reviewed, review] = useState(null);
  const [pending, mark] = useState('');
  const [feedback, notify] = useState('');
  const { kind, param, prompt, bot } = draft;

  function send(action, done) {
    if (action.op === 'confirm') setSecret('');
    review(null);
    mark(action.op);
    notify('');
    request('manage', 'automation panel ' + JSON.stringify(action), {}, () => {
      done?.();
      notify({ pause: '已暂停任务', remove: '已删除任务', confirm: '已启用任务' }[action.op] || '');
    });
  }
  function edit(rule) {
    setSecret('');
    setEditing(true);
    setOrigin(rule?.kind || '');
    notify('');
    review(null);
    setDraft(
      rule
        ? {
            kind: rule.kind,
            param: rule.param,
            bot: rule.bot,
            prompt: rule.prompt,
            source: rule.source,
            time: rule.time,
            mentions_only: rule.mentions_only,
            weekdays: rule.weekdays,
          }
        : emptyDraft,
    );
  }
  function change(patch) {
    setSecret('');
    setDraft({ ...draft, ...patch });
  }
  function leaveEditor() {
    setSecret('');
    review(null);
    setEditing(false);
    setOrigin('');
    setDraft(emptyDraft);
  }

  let data;
  if (listing) {
    try {
      data = JSON.parse(listing);
    } catch {
      data = null;
    }
  }
  if (!Array.isArray(data?.rules))
    return (
      <div className="flex items-center justify-between text-sm">
        {busy ? '正在读取自动化任务…' : '未能读取自动化任务'}
        {!busy && (
          <Button variant="outline" onClick={() => send({ op: 'list' })}>
            重试
          </Button>
        )}
      </div>
    );
  const { rules } = data;
  if (!editing && rules.length)
    return (
      <>
        <div className="flex items-center gap-2">
          <p className="mr-auto text-sm font-medium">任务 · {rules.length}</p>
          <Button variant="ghost" size="sm" disabled={busy} onClick={() => send({ op: 'list' })}>
            <RefreshCw data-icon="inline-start" />
            刷新
          </Button>
          <Button size="sm" disabled={busy} onClick={() => edit()}>
            <Plus data-icon="inline-start" />
            新建
          </Button>
        </div>
        {feedback && <output className="text-xs text-muted-foreground">{feedback}</output>}
        <RuleList {...{ rules, busy, edit, send }} />
      </>
    );

  // The request captures the exact form object. A late reply cannot arm an
  // edited or reopened form, even when its current field values happen to match.
  const preview = reviewed === draft ? data.preview : null;
  const previous = rules.find((r) => r.id === preview?.replaces);
  const daily = kind === 'daily' || kind === 'weekday';
  const collecting = kind === 'git' || kind === 'feishu';
  const minutes = kind === 'every' || kind === 'idle';
  const valid = minutes
    ? /^[0-9]+$/.test(param) && Number(param) >= 1 && Number(param) <= 10080
    : kind === 'after' ||
      (param.trim() &&
        (!collecting || (bot && draft.source?.trim() && (kind !== 'git' || draft.time))));
  const choices = bots.filter((b) => b.background).map((b) => [b.name, b.name]);
  const unavailable = bot && !choices.some(([key]) => key === bot);
  if (unavailable) choices.unshift([bot, bot + '（不可用）']);
  return (
    <>
      {rules.length > 0 && (
        <div className="flex items-center justify-between">
          <h3 className="text-sm font-medium">{origin ? '编辑任务' : '新建任务'}</h3>
          <Button size="sm" variant="ghost" disabled={busy} onClick={leaveEditor}>
            返回列表
          </Button>
        </div>
      )}
      {feedback && <output className="text-xs text-muted-foreground">{feedback}</output>}
      <fieldset className="grid min-w-0 gap-3" disabled={busy && pending !== 'preview'}>
        <Choice
          label="触发方式"
          options={Object.entries(triggers)}
          value={kind}
          onChange={(kind) =>
            change({
              kind,
              source: kind === 'git' ? 'main' : '',
              time: kind === 'git' ? '18:00' : '',
              weekdays: kind === 'git',
              mentions_only: kind === 'feishu',
              param: ['daily', 'weekday'].includes(kind)
                ? '09:00'
                : ['every', 'idle'].includes(kind)
                  ? '30'
                  : '',
            })
          }
        />
        {kind !== 'after' && (
          <label htmlFor="automation-parameter" className="grid min-w-0 gap-1 text-xs font-medium">
            {daily
              ? '执行时间'
              : minutes
                ? kind === 'idle'
                  ? '空闲分钟数'
                  : '间隔分钟数'
                : kind === 'feishu'
                  ? '飞书群 ID'
                  : kind === 'git'
                    ? '本地 Git 仓库根目录'
                    : '监听目录'}
            <Input
              id="automation-parameter"
              className={fieldClass}
              type={daily ? 'time' : minutes ? 'number' : 'text'}
              min={minutes ? 1 : undefined}
              max={minutes ? 10080 : undefined}
              placeholder={
                kind === 'feishu'
                  ? 'oc_…'
                  : kind === 'git'
                    ? '例如 C:\u005CProjects\u005Catd'
                    : kind === 'watch'
                      ? '文件夹路径'
                      : undefined
              }
              value={param}
              onChange={(e) => change({ param: e.target.value })}
            />
            {minutes && !valid && (
              <span role="alert" className="text-destructive">
                请输入 1 至 10080 之间的整数
              </span>
            )}
          </label>
        )}
        {collecting && (
          <>
            <label className="grid gap-1 text-xs font-medium">
              {kind === 'git' ? '本地分支' : '飞书 App ID'}
              <Input
                className={fieldClass}
                value={draft.source || ''}
                placeholder={kind === 'git' ? 'main' : 'cli_…'}
                onChange={(e) => change({ source: e.target.value })}
              />
            </label>
            {kind === 'git' ? (
              <Choice
                label="汇总频率"
                options={[
                  ['weekday', '工作日'],
                  ['daily', '每天'],
                ]}
                value={draft.weekdays ? 'weekday' : 'daily'}
                onChange={(v) => change({ weekdays: v === 'weekday' })}
              />
            ) : (
              <Choice
                label="消息范围"
                options={[
                  ['mentioned', '仅 @ 此应用机器人的文本'],
                  ['all', '全部群成员文本'],
                ]}
                value={draft.mentions_only ? 'mentioned' : 'all'}
                onChange={(v) => change({ mentions_only: v === 'mentioned' })}
              />
            )}
            {kind === 'git' && (
              <label htmlFor="git-summary-time" className="grid gap-1 text-xs font-medium">
                汇总时间
                <Input
                  id="git-summary-time"
                  className={fieldClass}
                  type="time"
                  value={draft.time || ''}
                  onChange={(e) => change({ time: e.target.value })}
                />
              </label>
            )}
            <p className="text-xs text-muted-foreground">
              {kind === 'git'
                ? '读取指定分支本地 reflog 中新提交的编号、时间和标题。只支持启用分支日志的普通仓库，不读取代码。'
                : '每 2 分钟读取群聊历史，在本机按范围筛选文本。需要自建应用已入群，并获准读取群聊历史。'}
            </p>
            {!bot && (
              <p className="text-xs text-status-amber">
                请选择允许后台运行的 Bot，可在 Bot 设置中开启。
              </p>
            )}
          </>
        )}
        <Choice
          label="执行 Bot"
          options={[['', collecting ? '请选择 Bot' : '默认模型'], ...choices].map(([key, name]) => [
            'bot:' + key,
            name,
          ])}
          value={'bot:' + (bot || '')}
          onChange={(value) => change({ bot: value.slice(4) || null })}
        />
        {unavailable && (
          <p role="alert" className="text-xs text-destructive">
            「{bot}」无法在后台执行，请选择其他 Bot。
          </p>
        )}
        <label htmlFor="automation-prompt" className="grid min-w-0 gap-1 text-xs font-medium">
          任务内容
          <Textarea
            id="automation-prompt"
            className={fieldClass}
            placeholder={
              kind === 'git'
                ? '根据提交记录撰写日报，保留提交编号'
                : kind === 'feishu'
                  ? '整理讨论结论、待办和截止时间'
                  : undefined
            }
            value={prompt}
            onChange={(e) => change({ prompt: e.target.value })}
          />
        </label>
      </fieldset>
      {origin && origin !== kind && (
        <p className="text-xs text-status-amber">更换触发方式将保留原任务。</p>
      )}
      {reviewed && reviewed !== draft && (
        <output className="text-xs text-status-amber">任务已修改，请重新预览。</output>
      )}
      {preview && <Review {...{ preview, previous, secret, setSecret }} />}
      <div className="sticky bottom-0 flex flex-wrap items-center justify-end gap-2 border-t bg-background py-3">
        {preview ? (
          <Button
            disabled={busy || (kind === 'feishu' && !secret.trim())}
            onClick={() =>
              send(
                {
                  op: 'confirm',
                  id: preview.id,
                  draft,
                  replaces: preview.replaces,
                  secret: kind === 'feishu' ? secret.trim() : undefined,
                },
                leaveEditor,
              )
            }
          >
            {previous ? '替换并启用' : '确认启用'}
          </Button>
        ) : (
          <Button
            disabled={busy || !prompt.trim() || !valid || !!unavailable}
            onClick={() => send({ op: 'preview', draft }, () => review(draft))}
          >
            {busy && pending === 'preview' ? '正在预览…' : '预览任务'}
          </Button>
        )}
      </div>
    </>
  );
}
