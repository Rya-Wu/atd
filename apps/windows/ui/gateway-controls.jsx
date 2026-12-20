import { ChevronDown, ChevronRight, Plus, Server } from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import {
  Command,
  CommandInput,
  CommandList,
  CommandItem,
  CommandEmpty,
} from '@atd/ui/components/command';
import { Popover, PopoverContent, PopoverTrigger } from '@atd/ui/components/popover';

export function Connections({ profiles, selected, choose, busy }) {
  return (
    <>
      <header className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="text-base font-semibold">模型连接</h2>
        <Button size="sm" variant="outline" disabled={busy} onClick={() => choose('')}>
          <Plus />
          添加连接
        </Button>
      </header>
      <Command label="已保存的连接" className="h-auto rounded-2xl border">
        <CommandInput placeholder="搜索连接或模型" />
        <CommandList className="max-h-none p-1">
          <CommandEmpty>没有匹配的连接</CommandEmpty>
          {Object.entries(profiles).map(([name, profile]) => (
            <CommandItem
              key={name}
              value={name}
              keywords={[profile.model, profile.base_url]}
              disabled={busy}
              onSelect={() => choose(name)}
              className="gap-3 rounded-xl px-3 py-3"
            >
              <span className="grid size-9 shrink-0 place-items-center rounded-xl bg-muted">
                <Server />
              </span>
              <span className="grid min-w-0 flex-1 gap-1">
                <span className="truncate font-medium">{name}</span>
                <span className="truncate text-xs text-muted-foreground">{profile.model}</span>
              </span>
              {selected === name && (
                <span className="shrink-0 text-xs text-status-green">使用中</span>
              )}
              <ChevronRight className="text-muted-foreground" />
            </CommandItem>
          ))}
        </CommandList>
      </Command>
    </>
  );
}

export function Capabilities({ result }) {
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button size="sm" variant="ghost" className="mr-auto px-1 text-xs text-muted-foreground">
          能力详情
          <ChevronDown />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" side="top" className="gap-2 text-sm">
        {[
          ['文字对话', result.chat],
          ['流式回复', result.stream],
          ['图片理解', result.vision],
          ['工具调用', result.tools],
          ...(result.tools && result.tool_stream != null
            ? [['工具流式回复', result.tool_stream]]
            : []),
        ].map(([label, available]) => (
          <div key={label} className="flex items-center justify-between gap-4">
            <span>{label}</span>
            <span className={available ? 'text-status-green' : 'text-muted-foreground'}>
              {available ? '可用' : '未通过检测'}
            </span>
          </div>
        ))}
      </PopoverContent>
    </Popover>
  );
}

export function ContextLimit({ value, verified }) {
  return (
    <div className="flex items-center justify-between gap-3 rounded-xl bg-muted px-3 py-2 text-sm">
      <span>上下文最大长度</span>
      <output className="text-xs text-muted-foreground tabular-nums">
        {value ? value.toLocaleString() + ' tokens' : verified ? '网关未提供' : '待检测'}
      </output>
    </div>
  );
}
