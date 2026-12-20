import { ArrowUp, Sparkles, X } from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import { InputGroup, InputGroupAddon, InputGroupTextarea } from '@atd/ui/components/input-group';
import { Popover, PopoverAnchor, PopoverContent } from '@atd/ui/components/popover';

const presets = [
  ['润色', '润色表达，保留原意和语气。'],
  ['精简', '删去冗余，保留事实和关键细节。'],
  ['扩写', '展开说明，保持原意，不添加未经提供的事实。'],
];

export function DocumentActions({
  target,
  different,
  note,
  text,
  write,
  send,
  clear,
  dismiss,
  compose,
  source,
}) {
  const prompt = target.kind === 'prompt';
  const enabled = note.trim() && !different;
  return (
    <Popover
      open
      onOpenChange={(v) => {
        if (!v) dismiss();
      }}
    >
      <PopoverAnchor virtualRef={target.anchor} />
      <PopoverContent
        key={target.kind}
        aria-label="AI 编辑"
        sideOffset={8}
        collisionBoundary={target.boundary}
        className={
          prompt
            ? 'w-80 min-w-0 gap-2 rounded-2xl p-2'
            : 'min-w-0 flex-row flex-wrap items-center gap-0.5 rounded-2xl p-1'
        }
        onOpenAutoFocus={(e) => {
          e.preventDefault();
          if (prompt) e.target.querySelector('textarea')?.focus();
        }}
        onCloseAutoFocus={(e) => e.preventDefault()}
      >
        {target.kind === 'unsupported' ? (
          <Button variant="ghost" size="sm" onClick={source}>
            在原文中选择
          </Button>
        ) : different ? (
          <>
            <span className="px-2 text-xs text-status-amber">修改范围已变</span>
            <Button size="sm" variant="secondary" onClick={() => write(note)}>
              改用当前范围
            </Button>
            <Button size="sm" variant="ghost" onClick={clear}>
              放弃草稿
            </Button>
          </>
        ) : prompt ? (
          <>
            <div className="flex items-center gap-2 px-1 text-xs text-muted-foreground">
              <Sparkles className="size-3.5 shrink-0 text-ring" />
              <span className="flex-1 truncate">{text || '在光标处写作'}</span>
              <Button variant="ghost" size="icon-xs" aria-label="放弃修改意见" onClick={clear}>
                <X />
              </Button>
            </div>
            <InputGroup className="border-ring/35 bg-background">
              <InputGroupTextarea
                aria-label="修改意见"
                placeholder={text ? '希望怎么改？' : '写点什么？'}
                className="max-h-28 min-h-10 text-sm"
                value={note}
                onChange={(e) => write(e.target.value)}
                onKeyDown={(e) => {
                  if (
                    e.key !== 'Enter' ||
                    e.shiftKey ||
                    e.altKey ||
                    e.nativeEvent.isComposing ||
                    e.keyCode === 229
                  )
                    return;
                  e.preventDefault();
                  if (enabled && !e.repeat) send();
                }}
              />
              <InputGroupAddon align="inline-end">
                <Button
                  size="icon-sm"
                  className="rounded-full"
                  aria-label="生成建议"
                  disabled={!enabled}
                  onClick={send}
                >
                  <ArrowUp />
                </Button>
              </InputGroupAddon>
            </InputGroup>
          </>
        ) : (
          <>
            <Button size="sm" variant="secondary" onClick={() => compose()}>
              <Sparkles className="text-ring" />
              AI 编辑
            </Button>
            {presets.map(([label, value]) => (
              <Button key={label} size="sm" variant="ghost" onClick={() => compose(value)}>
                {label}
              </Button>
            ))}
          </>
        )}
      </PopoverContent>
    </Popover>
  );
}
