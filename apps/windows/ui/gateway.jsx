import { Popover, PopoverContent, PopoverTrigger } from '@atd/ui/components/popover';
import { useMemo, useState } from 'react';
import { Button } from './hint-button';
import { Input } from '@atd/ui/components/input';
import { InputGroup, InputGroupInput } from '@atd/ui/components/input-group';
import { Switch } from '@atd/ui/components/switch';
import {
  Plus,
  Trash2,
  Check,
  Server,
  Eye,
  EyeOff,
  ChevronDown,
  SlidersHorizontal,
} from 'lucide-react';
import { Question } from './question';
import { endpoint } from './endpoint';
import {
  gatewayGroups,
  newModel,
  validateGateway,
  withoutGateway,
  saveGateway,
} from './gateway-models';

function blank() {
  return { name: '', url: '', key: '', models: [newModel()] };
}
export function Gateway({ data, configure, busy, configuring, fieldClass }) {
  const groups = useMemo(() => gatewayGroups(data), [data]);
  const initial =
    groups.find((group) => group.models.some((m) => m.key === data.selected)) ?? groups[0];
  // Follow the saved profiles until the user chooses a gateway or starts editing.
  const [selected, select] = useState();
  const original =
    selected === undefined ? initial : groups.find((group) => group.name === selected);
  const [empty] = useState(blank);
  const [draft, edit] = useState(null);
  const g = draft ?? original ?? empty;
  const [visible, show] = useState(false);
  const [advanced, expand] = useState('');
  const [question, ask] = useState(null);
  const [touched, touch] = useState(false);
  const models = g.models;
  function update(p) {
    select(original?.name ?? null);
    edit({ ...g, ...p });
  }
  function change(i, p) {
    update({ models: models.map((r, n) => (i === n ? { ...r, ...p } : r)) });
  }
  function open(next) {
    select(next?.name ?? null);
    edit(null);
    touch(false);
    show(false);
    expand('');
  }
  function choose(next) {
    if (next?.name === original?.name) return;
    if (!draft) return open(next);
    ask({
      title: '放弃未保存的修改？',
      text: g.name,
      action: '放弃修改',
      answer: (ok) => {
        if (ok) open(next);
      },
    });
  }
  const error = validateGateway(g, groups, original);
  const inputClass = fieldClass + ' h-9 rounded-xl bg-background';
  return (
    <fieldset disabled={configuring} className="grid min-w-0 gap-4 text-sm">
      <header className="flex items-center justify-between">
        <h2 className="text-lg font-semibold">模型设置</h2>
        <Button variant="outline" disabled={!original} onClick={() => choose()}>
          <Plus />
          新建网关
        </Button>
      </header>
      {groups.length > 0 && (
        <nav className="flex min-w-0 flex-wrap gap-1 border-b pb-3" aria-label="网关">
          {groups.map((e) => (
            <Button
              key={e.name}
              variant={original?.name === e.name ? 'default' : 'ghost'}
              aria-current={original?.name === e.name ? 'true' : undefined}
              onClick={() => choose(e)}
              className="max-w-full"
            >
              <Server />
              <span className="truncate">{e.name}</span>
              <span className="text-xs opacity-70">{e.models.length}</span>
            </Button>
          ))}
          {!original && <span className="self-center px-2 font-medium">新网关</span>}
        </nav>
      )}
      <div className="grid gap-3 sm:grid-cols-3">
        <label htmlFor="gateway-name" className="grid min-w-0 gap-1.5">
          网关名称
          <Input
            id="gateway-name"
            className={inputClass}
            value={g.name}
            onChange={(e) => update({ name: e.target.value })}
            placeholder="主网关"
          />
        </label>
        <label htmlFor="gateway-url" className="grid min-w-0 gap-1.5 sm:col-span-2">
          网关地址
          <Input
            id="gateway-url"
            className={inputClass}
            value={g.url}
            onChange={(e) =>
              update({
                url: e.target.value,
                key: endpoint(g.url)?.origin !== endpoint(e.target.value)?.origin ? '' : g.key,
              })
            }
            placeholder="https://…/v1"
          />
        </label>
      </div>
      <div className="grid gap-1.5">
        <label htmlFor="gateway-key">API 密钥</label>
        <div className="relative">
          <Input
            id="gateway-key"
            className={inputClass + ' pr-10'}
            autoComplete="off"
            type={visible ? 'text' : 'password'}
            value={g.key}
            onChange={(e) => update({ key: e.target.value })}
            placeholder={
              original && endpoint(original.url)?.base === endpoint(g.url)?.base
                ? '留空保留原密钥'
                : '选填'
            }
          />
          <Button
            className="absolute top-1 right-1"
            variant="ghost"
            size="icon-sm"
            aria-label="显示或隐藏密钥"
            onClick={() => show(!visible)}
          >
            {visible ? <EyeOff /> : <Eye />}
          </Button>
        </div>
      </div>
      <section className="grid min-w-0 gap-2">
        <header className="flex items-center justify-between">
          <h3 className="font-semibold">模型列表</h3>
          <Button
            variant="ghost"
            onClick={() => {
              update({ models: [...models, newModel()] });
              requestAnimationFrame(() =>
                document.getElementById('model-' + models.length)?.focus(),
              );
            }}
          >
            <Plus />
            添加模型
          </Button>
        </header>
        <div className="@container min-w-0 divide-y overflow-hidden rounded-2xl border">
          <div className="gateway-line bg-muted text-xs text-muted-foreground">
            <span>模型 ID</span>
            <span>上下文长度</span>
            <span className="hidden text-center @sm:block">工具</span>
            <span className="hidden text-center @sm:block">生图</span>
          </div>
          {models.map((r, i) => (
            <div key={r.key}>
              <div className="gateway-line">
                <Input
                  className={inputClass}
                  id={'model-' + i}
                  aria-label={'模型 ID ' + (i + 1)}
                  value={r.id}
                  placeholder="模型 ID"
                  onChange={(e) => change(i, { id: e.target.value })}
                />
                <ContextLimit
                  value={r.limit}
                  label={'上下文长度 ' + (i + 1)}
                  onChange={(limit) => change(i, { limit })}
                />
                <label
                  htmlFor={'tools-' + i}
                  className="flex items-center justify-center gap-1 text-xs"
                >
                  <span className="@sm:hidden">工具</span>
                  <Switch
                    id={'tools-' + i}
                    aria-label={'工具调用 ' + (r.id || i + 1)}
                    checked={r.features.tools}
                    onCheckedChange={(tools) => change(i, { features: { ...r.features, tools } })}
                  />
                </label>
                <label
                  htmlFor={'art-' + i}
                  className="flex items-center justify-center gap-1 text-xs"
                >
                  <span className="@sm:hidden">生图</span>
                  <Switch
                    id={'art-' + i}
                    aria-label={'生图 ' + (r.id || i + 1)}
                    checked={r.art}
                    onCheckedChange={(art) => change(i, { art })}
                  />
                </label>
                <Button
                  variant="ghost"
                  size="icon-xs"
                  title="模型能力"
                  aria-label={'模型能力 ' + (r.id || i + 1)}
                  aria-expanded={advanced === r.key}
                  onClick={() => expand(advanced === r.key ? '' : r.key)}
                >
                  <SlidersHorizontal />
                </Button>
                <Button
                  variant="ghost"
                  size="icon-xs"
                  title="移除模型"
                  aria-label={'移除模型 ' + (r.id || i + 1)}
                  disabled={models.length === 1}
                  onClick={() => update({ models: models.filter((_, n) => i !== n) })}
                >
                  <Trash2 />
                </Button>
              </div>
              {advanced === r.key && (
                <div className="flex flex-wrap gap-4 px-4 pb-3 text-xs">
                  {[
                    ['vision', '图片输入'],
                    ['stream', '流式输出'],
                  ].map(([key, label]) => (
                    <label key={key} className="flex items-center gap-2">
                      {label}
                      <Switch
                        checked={r.features[key]}
                        onCheckedChange={(value) => {
                          const features = { ...r.features, [key]: value };
                          // A manual choice supersedes the old tool transport probe.
                          if (key === 'stream') delete features.tool_stream;
                          change(i, { features });
                        }}
                      />
                    </label>
                  ))}
                </div>
              )}
            </div>
          ))}
        </div>
      </section>
      {error && touched && (
        <output role="alert" className="text-xs text-destructive">
          {error}
        </output>
      )}
      <footer className="flex flex-wrap items-center justify-end gap-2 border-t pt-4">
        {original && (
          <Button
            variant="ghost"
            className="mr-auto text-destructive"
            disabled={busy}
            onClick={() =>
              ask({
                title: '删除网关？',
                text: '将移除「' + original.name + '」及其模型和密钥。',
                action: '删除',
                answer: (yes) => {
                  if (yes) configure(withoutGateway(data, original));
                },
              })
            }
          >
            删除网关
          </Button>
        )}
        <Button variant="ghost" onClick={() => open(original || initial)}>
          取消
        </Button>
        <Button
          disabled={busy || !!(error && touched)}
          onClick={() => {
            touch(true);
            if (!error) configure(saveGateway(data, g, original), g.key.trim() || undefined);
          }}
        >
          <Check />
          {configuring ? '正在保存…' : '保存配置'}
        </Button>
      </footer>
      <Question question={question} close={() => ask(null)} />
    </fieldset>
  );
}

const presets = [
  ['64K', 65536],
  ['128K', 131072],
  ['256K', 262144],
  ['1M', 1048576],
];
function ContextLimit({ value, label, onChange }) {
  const [open, setOpen] = useState(false);
  return (
    <InputGroup className="h-9 rounded-xl bg-background focus-within:border-ring">
      <InputGroupInput
        className="px-1.5 text-sm tabular-nums"
        inputMode="numeric"
        aria-label={label}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
      <Popover open={open} onOpenChange={setOpen}>
        <PopoverTrigger asChild>
          <Button variant="ghost" size="icon-xs" aria-label={label + ' 预设'}>
            <ChevronDown />
          </Button>
        </PopoverTrigger>
        <PopoverContent align="end" className="w-36 min-w-0 gap-0 p-1">
          {presets.map(([name, n]) => (
            <Button
              key={name}
              variant="ghost"
              className="justify-between"
              onClick={() => {
                onChange(n);
                setOpen(false);
              }}
            >
              {name}
              {n === +value && <Check />}
            </Button>
          ))}
        </PopoverContent>
      </Popover>
    </InputGroup>
  );
}
