import { selectImage } from './gateway-models';
import { useMemo } from 'react';
import { captureActions } from './quick-actions';
import { Button } from './hint-button';
import { Popover, PopoverContent, PopoverTrigger } from '@atd/ui/components/popover';
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  CommandGroup,
  CommandShortcut,
} from '@atd/ui/components/command';
import { Metrics } from './metrics';
import { stats } from './request-stats';
import { BotAvatar } from './bot-avatar';
import {
  Archive,
  ChevronDown,
  Cpu,
  FolderOpen,
  Gauge,
  Paperclip,
  Plus,
  ScanText,
  Settings2,
  Sparkles,
} from 'lucide-react';

const compactNumber = new Intl.NumberFormat('en-US', {
  notation: 'compact',
  maximumFractionDigits: 1,
});
function tokens(value) {
  return compactNumber.format(value).replace('K', 'k');
}

export function ComposerMenus({
  launcher,
  hasPreview,
  setMenuContent,
  popup,
  menu,
  blocked,
  bot,
  bots,
  switchBot,
  model,
  data,
  switchModel,
  canSelectModel,
  configure,
  task,
  folder,
  context,
  compact,
  show,
  skills,
  edit,
  draft,
  post,
  small,
}) {
  const close = () => menu('');
  function bind(name) {
    return { open: popup === name, onOpenChange: (open) => menu(open ? name : '') };
  }
  function choose(fn) {
    return () => {
      close();
      fn();
    };
  }
  const profile = data.profiles?.[data.selected];
  const sample = stats(profile, context);
  const ratio = sample.window ? tokens(sample.used) + '/' + tokens(sample.window) : '—';
  const { models, counts } = useMemo(() => {
    const models = Object.entries(data.profiles || {}).filter(([, p]) => p.model);
    const counts = new Map();
    for (const [, p] of models) counts.set(p.model, (counts.get(p.model) || 0) + 1);
    return { models, counts };
  }, [data.profiles]);
  const generators = models.filter(
    ([, p]) =>
      profile?.gateway &&
      p.gateway === profile.gateway &&
      p.base_url === profile.base_url &&
      p.can_generate,
  );
  const duplicate = (id) => counts.get(id) > 1;
  const tools = [
    ['添加附件', Paperclip, () => post('attach')],
    [folder ? '更换工作目录' : '工作目录', FolderOpen, () => post('folder')],
    ['截图识字', ScanText, () => post('region', 'extract')],
    ['设置', Settings2, () => show('设置')],
    ...captureActions.map(([, label, Icon, run]) => [label, Icon, run]),
  ];
  const placement = launcher
    ? {
        ref: setMenuContent,
        side: 'top',
        align: 'center',
        avoidCollisions: false,
        sideOffset: 0,
        collisionPadding: 0,
        className:
          'launcher-add max-h-none min-w-0 max-w-none gap-1 rounded-xl p-1 data-open:animate-none data-closed:animate-none',
      }
    : { side: 'top', align: 'start', className: 'w-64 gap-0 p-1' };
  const availableBots = bots.filter((b) => b.id || bot.id);
  return (
    <>
      <Popover {...bind('add')}>
        <PopoverTrigger asChild>
          <Button
            variant="ghost"
            size={launcher ? 'icon' : 'icon-sm'}
            className={launcher ? 'order-first rounded-full text-foreground' : undefined}
            aria-label="添加和更多操作"
          >
            <Plus />
          </Button>
        </PopoverTrigger>
        <PopoverContent {...placement}>
          <Command label="添加和更多操作" className="min-h-0">
            <CommandInput placeholder="搜索操作、SKILL 和 Bot" />
            <CommandList className={launcher ? 'add-options max-h-44' : 'add-options max-h-64'}>
              <CommandEmpty>没有匹配的操作</CommandEmpty>
              <CommandGroup heading="应用操作">
                {tools.map(([label, Icon, fn]) => (
                  <CommandItem
                    key={label}
                    disabled={blocked && Icon !== Settings2}
                    onSelect={choose(fn)}
                  >
                    <Icon />
                    {label}
                  </CommandItem>
                ))}
              </CommandGroup>
              {!!skills.length && (
                <CommandGroup heading="Agent SKILL">
                  {skills.map((name) => {
                    const locked = bot.id && !bot.skills.includes(name);
                    return (
                      <CommandItem
                        key={name}
                        value={'SKILL /' + name}
                        disabled={blocked || !!locked}
                        onSelect={choose(() =>
                          edit('/' + name + ' ' + draft.replace(/^\/[^/\s]*\s*/, '')),
                        )}
                      >
                        <Sparkles />
                        <span className="truncate">/{name}</span>
                        {locked && <CommandShortcut>未授权</CommandShortcut>}
                      </CommandItem>
                    );
                  })}
                </CommandGroup>
              )}
              {!!availableBots.length && (
                <CommandGroup heading="Bot">
                  {availableBots.map((b) => (
                    <CommandItem
                      key={b.id}
                      value={'Bot ' + b.name}
                      disabled={blocked}
                      data-checked={b.id === bot.id}
                      onSelect={choose(() => switchBot(b))}
                    >
                      <BotAvatar bot={b} className="size-4" />
                      <span className="truncate">{b.name}</span>
                    </CommandItem>
                  ))}
                </CommandGroup>
              )}
              <CommandGroup heading="对话">
                <CommandItem disabled={!task || blocked} onSelect={choose(compact)}>
                  <Archive />
                  压缩对话<CommandShortcut>/compact</CommandShortcut>
                </CommandItem>
              </CommandGroup>
            </CommandList>
          </Command>
        </PopoverContent>
      </Popover>
      {!launcher && (
        <>
          <div className="min-w-0 flex-1" />
          <Popover {...bind('context')}>
            <PopoverTrigger asChild>
              <Button
                variant="ghost"
                size="xs"
                aria-label={'上下文用量 ' + ratio}
                title={'上下文用量 · ' + ratio}
                className="shrink-0 gap-1 px-1 text-xs text-muted-foreground tabular-nums has-[>svg]:px-1"
              >
                <Gauge className="hidden size-3.5 @sm:inline" />
                {ratio}
              </Button>
            </PopoverTrigger>
            <PopoverContent
              {...placement}
              side="top"
              align="center"
              onOpenAutoFocus={(e) => e.preventDefault()}
              collisionPadding={10}
              sideOffset={10}
              className="context-details w-80 max-w-full min-w-0 overflow-y-auto rounded-2xl p-4"
            >
              <Metrics
                model={model}
                stats={sample}
                compact={choose(compact)}
                disabled={!task || blocked}
              />
            </PopoverContent>
          </Popover>
        </>
      )}
      {hasPreview && (
        <span className="mr-auto min-w-0 truncate text-xs text-muted-foreground">
          {bot.name || '默认助手'}
        </span>
      )}
      {!models.length ? (
        <Button
          variant="ghost"
          size="sm"
          className="shrink-0 px-2 text-muted-foreground"
          onClick={() => show('模型设置')}
          disabled={blocked}
        >
          设置模型
        </Button>
      ) : (
        <Popover {...bind('model')}>
          <PopoverTrigger asChild>
            <Button
              disabled={!canSelectModel}
              variant="ghost"
              size="sm"
              aria-label={'切换模型 · ' + model}
              className={
                launcher
                  ? 'model-trigger w-32 max-w-1/3 min-w-0 shrink justify-between gap-1 px-2 text-foreground has-[>svg]:px-2'
                  : 'model-trigger min-w-0 shrink gap-1 px-1 text-foreground has-[>svg]:px-1 ' +
                    (small ? 'max-w-28' : 'max-w-44')
              }
            >
              <span
                className="truncate"
                title={(profile?.gateway || data.selected) + ' · ' + model}
              >
                {duplicate(model) ? profile?.gateway || data.selected : model}
              </span>
              <ChevronDown className="size-3.5" />
            </Button>
          </PopoverTrigger>
          <PopoverContent
            {...placement}
            align="end"
            className={
              launcher
                ? 'model-choices launcher-model max-h-none max-w-none min-w-0 gap-1 rounded-xl p-0 data-closed:animate-none'
                : 'model-choices ' + placement.className
            }
          >
            <Command
              tabIndex={launcher ? 0 : undefined}
              label="选择已有模型"
              className="min-h-0 rounded-xl outline-none"
            >
              {!launcher && <CommandInput placeholder="搜索已保存的模型…" />}
              <CommandList className="max-h-40" gutter="none">
                <CommandEmpty>没有匹配的模型</CommandEmpty>
                {models.map(([key, p]) => (
                  <CommandItem
                    key={key}
                    value={key + ' ' + p.model}
                    keywords={[p.gateway || key]}
                    title={(p.gateway || key) + ' · ' + p.model}
                    data-checked={key === data.selected}
                    onSelect={choose(() => switchModel(key))}
                    className={launcher ? 'gap-1 px-1 text-xs' : undefined}
                  >
                    {!launcher && <Cpu />}
                    <span className="grid min-w-0">
                      <span className="truncate">
                        {launcher && duplicate(p.model) ? p.gateway || key : p.model}
                      </span>
                      {!launcher && (
                        <small className="truncate text-muted-foreground">{p.gateway || key}</small>
                      )}
                    </span>
                  </CommandItem>
                ))}
                {!!generators.length && (
                  <CommandGroup heading="生图模型">
                    {generators.map(([key, p]) => (
                      <CommandItem
                        key={key}
                        value={'生图 ' + p.model}
                        disabled={blocked}
                        data-checked={profile.image_model === p.model}
                        onSelect={choose(() => {
                          if (profile.image_model !== p.model)
                            configure(selectImage(data, p.model));
                        })}
                      >
                        <span className="truncate">{p.model}</span>
                      </CommandItem>
                    ))}
                  </CommandGroup>
                )}
                <CommandItem value="模型设置" onSelect={choose(() => show('模型设置'))}>
                  <Settings2 />
                  模型设置
                </CommandItem>
              </CommandList>
            </Command>
          </PopoverContent>
        </Popover>
      )}
    </>
  );
}
