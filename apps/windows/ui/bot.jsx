import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  DropdownMenuCheckboxItem,
} from '@atd/ui/components/dropdown-menu';
import { ChevronDown } from 'lucide-react';
import { BotWork } from './bot-work';
import { BotAvatar, AvatarField } from './bot-avatar';
import { useState } from 'react';
import { Question } from './question';
import { Button } from './hint-button';
import { Input } from '@atd/ui/components/input';
import { Textarea } from '@atd/ui/components/textarea';
import { Switch } from '@atd/ui/components/switch';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { ArrowLeft, Check, ChevronRight, Plus } from 'lucide-react';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@atd/ui/components/select';

const empty = {
  name: '',
  prompt: '',
  model: '',
  keywords: '',
  skills: [],
  mcp: [],
  caps: [],
  background: false,
};
const permissions = {
  files: '读取附件',
  image: '图片输入',
  tools: '本机目录、工作区文件与任务清单',
  web: '联网搜索',
  shell: '执行已授权的终端命令',
  agents: '启动子代理',
  memory: '使用记忆',
};

function asDraft(bot) {
  return bot ? { ...bot, keywords: bot.keywords.join('，') } : empty;
}

function AccessList({ title, items, chosen, change, label, placeholder, description }) {
  const [query, filter] = useState('');
  const keys = Array.from(new Set([...(items || []), ...chosen]));
  const matches = keys.filter((k) =>
    k.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()),
  );
  return (
    <div className="grid min-w-0 gap-2">
      <h4 className="text-sm font-medium">{title}</h4>
      {description && <p className="text-xs leading-5 text-muted-foreground">{description}</p>}
      {keys.length > 8 && (
        <Input
          aria-label={'搜索' + title}
          value={query}
          onChange={(e) => filter(e.target.value)}
          placeholder="搜索名称…"
        />
      )}
      {!items && (
        <p role="alert" className="text-xs text-destructive">
          无法读取服务列表，请检查本机策略。
        </p>
      )}
      {!matches.length && items && (
        <p className="text-xs text-muted-foreground">
          {keys.length ? '没有匹配的结果' : placeholder}
        </p>
      )}
      <ScrollArea className="max-h-32">
        <div className="flex flex-wrap gap-2">
          {matches.map((k) => {
            const selected = chosen.includes(k);
            const text = label ? label(k) : k;
            return (
              <Button
                key={k}
                className="max-w-full gap-1 aria-pressed:bg-ring/10 aria-pressed:text-status-blue"
                aria-pressed={selected}
                size="sm"
                variant={selected ? 'secondary' : 'outline'}
                disabled={!selected && chosen.length >= 64}
                onClick={() => change(selected ? chosen.filter((x) => x !== k) : [...chosen, k])}
              >
                {selected && <Check />}
                <span className="truncate" title={text}>
                  {text}
                </span>
                {items && !items.includes(k) && ' · 已失效'}
              </Button>
            );
          })}
        </div>
      </ScrollArea>
    </div>
  );
}

function BotList({ bots, edit, busy, switchBot }) {
  return (
    <>
      <div className="flex items-center justify-between gap-3">
        <h3 className="text-base font-semibold">我的 Bot</h3>
        <Button disabled={busy} size="sm" onClick={() => edit(empty)}>
          <Plus />
          新建 Bot
        </Button>
      </div>
      {!bots.length && (
        <p className="py-6 text-center text-sm text-muted-foreground">
          创建 Bot，为不同任务分配职责、SKILL 和 MCP 工具。
        </p>
      )}
      <div className="divide-y">
        {bots.map((bot) => (
          <div key={bot.id} className="flex min-w-0 items-center gap-3">
            <button
              aria-label={'编辑' + bot.name}
              disabled={busy}
              onClick={() => edit(asDraft(bot))}
              className="group flex min-w-0 flex-1 items-center gap-3 py-4 text-left"
            >
              <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-muted group-hover:bg-ring/10">
                <BotAvatar bot={bot} className={bot.avatar ? 'size-10' : 'size-5 text-ring'} />
              </span>
              <span className="grid min-w-0 flex-1 gap-1">
                <span className="truncate font-medium">{bot.name}</span>
                <span className="line-clamp-2 text-sm leading-5 wrap-anywhere text-muted-foreground">
                  {bot.prompt}
                </span>
                <span className="text-xs text-muted-foreground">
                  {bot.skills.length} 项 SKILL · {bot.mcp.length} 个 MCP 工具 ·{' '}
                  {bot.background ? '允许后台运行' : '仅手动运行'}
                </span>
              </span>
            </button>
            <Button variant="secondary" size="sm" disabled={busy} onClick={() => switchBot(bot)}>
              对话
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              title="编辑 Bot"
              aria-label={'设置' + bot.name}
              disabled={busy}
              onClick={() => edit(asDraft(bot))}
            >
              <ChevronRight />
            </Button>
          </div>
        ))}
      </div>
    </>
  );
}

export function BotSettings({
  profiles,
  botWork,
  bots,
  switchBot,
  manage,
  busy,
  fieldClass,
  skills,
  servers,
}) {
  const [draft, edit] = useState(null);
  const [question, ask] = useState(null);
  if (!draft)
    return (
      <BotWork {...botWork} {...{ bots, busy, manage }}>
        <BotList {...{ bots, edit, busy, switchBot }} />
      </BotWork>
    );
  const change = (field, value) => edit({ ...draft, [field]: value });
  const models = Array.from(
    new Set([...Object.values(profiles).map((p) => p.model), draft.model].filter(Boolean)),
  );
  const name = draft.name.trim();
  const bytes = (s) => new TextEncoder().encode(s).length;
  const duplicate = name !== draft.id && bots.some((b) => b.name === name);
  const invalid = name && (!/^[\p{L}\p{N}_-]+$/u.test(name) || bytes(name) > 100);
  const long = bytes(draft.prompt) > 8192;
  const save = () => {
    const { id: _id, ...value } = draft;
    value.name = name;
    value.keywords = draft.keywords
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter(Boolean);
    manage('bot save ' + JSON.stringify(value), () => edit(null));
  };
  function back() {
    const original = asDraft(bots.find((b) => b.id === draft.id));
    if (JSON.stringify(draft) === JSON.stringify(original)) return edit(null);
    ask({
      title: '放弃尚未保存的修改？',
      text: '返回列表会丢弃当前修改。',
      action: '放弃修改',
      answer: (ok) => {
        if (ok) edit(null);
      },
    });
  }
  return (
    <>
      <Question question={question} close={() => ask(null)} />
      <div className="flex items-center gap-2">
        <Button
          title="返回列表"
          aria-label="返回 Bot 列表"
          size="icon-sm"
          variant="ghost"
          disabled={busy}
          onClick={back}
        >
          <ArrowLeft />
        </Button>
        <h3 className="min-w-0 flex-1 truncate font-semibold">{draft.id || '新建 Bot'}</h3>
        <Button
          size="sm"
          disabled={busy || !name || invalid || duplicate || !draft.prompt.trim() || long}
          onClick={save}
        >
          {draft.id && draft.id !== name ? '另存为新 Bot' : '保存 Bot'}
        </Button>
      </div>
      <fieldset disabled={busy} className="grid min-w-0 gap-5">
        <AvatarField value={draft} change={(v) => edit((old) => ({ ...old, avatar: v }))} />
        <label className="grid min-w-0 gap-1 text-xs font-medium">
          名称
          <Input
            className={fieldClass}
            required
            value={draft.name}
            onChange={(e) => change('name', e.target.value)}
            placeholder="例如，代码观察员"
          />
          {duplicate && (
            <span role="alert" className="text-destructive">
              名称已被使用。
            </span>
          )}
          {invalid && (
            <span role="alert" className="text-destructive">
              仅支持文字、数字、下划线和短横线，最多 100 字节。
            </span>
          )}
        </label>
        <label className="grid min-w-0 gap-1 text-xs font-medium">
          职责与指令
          <Textarea
            className={fieldClass + ' max-h-40 min-h-20'}
            required
            value={draft.prompt}
            onChange={(e) => change('prompt', e.target.value)}
            placeholder="说明数据来源、任务边界和交付格式"
          />
          {long && (
            <span role="alert" className="text-destructive">
              请缩短至 8192 字节以内。
            </span>
          )}
        </label>
        <div className="grid min-w-0 gap-3 text-xs font-medium sm:grid-cols-2">
          <div className="grid min-w-0 gap-1">
            模型
            <Select
              disabled={busy}
              value={draft.model ? 'model:' + draft.model : 'auto'}
              onValueChange={(val) => change('model', val === 'auto' ? '' : val.slice(6))}
            >
              <SelectTrigger aria-label="Bot 模型" className={'w-full ' + fieldClass}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="auto">跟随当前连接</SelectItem>
                {models.map((m) => (
                  <SelectItem key={m} value={'model:' + m}>
                    {m}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <label htmlFor="bot-keywords" className="grid min-w-0 gap-1">
            任务关键词
            <Input
              id="bot-keywords"
              className={fieldClass}
              value={draft.keywords}
              onChange={(e) => change('keywords', e.target.value)}
              placeholder="用逗号分隔，留空则手动选择"
            />
          </label>
        </div>
        <div className="grid min-w-0 gap-2">
          <h4 className="text-sm font-medium">输入与工具权限</h4>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button
                variant="outline"
                className="min-w-0 justify-between"
                aria-label="输入与工具权限"
              >
                <span className="truncate">
                  {draft.caps.map((k) => permissions[k]).join('、') || '选择权限'}
                </span>
                <ChevronDown />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="start">
              {Object.entries(permissions).map(([key, name]) => (
                <DropdownMenuCheckboxItem
                  key={key}
                  checked={draft.caps.includes(key)}
                  onSelect={(event) => event.preventDefault()}
                  onCheckedChange={(checked) =>
                    change(
                      'caps',
                      checked ? [...draft.caps, key] : draft.caps.filter((k) => k !== key),
                    )
                  }
                >
                  {name}
                </DropdownMenuCheckboxItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
        <AccessList
          title="可用 Agent SKILL"
          items={skills}
          chosen={draft.skills}
          label={(key) => '/' + key}
          change={(v) => change('skills', v)}
          placeholder="请先在设置中上传 SKILL 压缩包。"
          description={skills.length ? '来自设置中导入的 SKILL。' : null}
        />
        <AccessList
          title="MCP 工具"
          items={servers}
          chosen={draft.mcp}
          change={(v) => change('mcp', v)}
          placeholder="请先在设置中添加并启用 MCP 服务。"
          description={servers?.length ? '操作仍受工作区权限、连接和系统策略限制。' : null}
        />
        <label
          htmlFor="bot-background"
          className="flex items-center justify-between gap-2 text-sm font-medium"
        >
          允许后台自动化任务调用
          <Switch
            id="bot-background"
            disabled={busy}
            checked={draft.background}
            onCheckedChange={(on) => change('background', on)}
          />
        </label>
      </fieldset>
      {draft.id && (
        <Button
          disabled={busy}
          size="sm"
          variant="ghost"
          className="w-fit text-destructive"
          onClick={() => manage('bot remove ' + draft.id, () => edit(null))}
        >
          删除 Bot
        </Button>
      )}
    </>
  );
}
