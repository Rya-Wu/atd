import { useState } from 'react';
import { Contrast, Minus, PanelLeft, Square, Maximize2, Minimize2, X } from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import { Popover, PopoverContent, PopoverTrigger } from '@atd/ui/components/popover';
import { Slider } from '@atd/ui/components/slider';
import { Separator } from '@atd/ui/components/separator';

export function WindowBar({
  post,
  title,
  large,
  workspace,
  toggleRail,
  background,
  tint,
  paintBackground,
}) {
  const command = (action) => post('window', action);
  const drag = (e) => {
    if (e.button === 0) {
      e.preventDefault();
      command('drag');
    }
  };
  const button = (Icon, name, onClick, pressed, className) => (
    <Button
      variant="ghost"
      size="icon-sm"
      title={name}
      aria-label={name}
      onClick={onClick}
      aria-pressed={pressed}
      className={className}
    >
      <Icon />
    </Button>
  );
  const [preview, setPreview] = useState(null);
  const { value: saved, unavailable } = background;
  const opacity = preview?.origin === background ? preview.value : saved;
  const percent = Math.round(opacity / 2.55) + '%';
  const update = (value, commit = false) => {
    // Radix can omit a commit if the pointer returns to its initial value.
    // Never replace the saved setting with a transient sample.
    paintBackground(value, commit);
    if (commit) tint({ value });
    else setPreview({ origin: background, value });
  };
  if (!large)
    return (
      <header className="flex h-9 shrink-0 select-none items-center gap-1 px-2 text-muted-foreground">
        <div
          className="flex h-full min-w-0 flex-1 cursor-move items-center px-2"
          onPointerDown={drag}
          onDoubleClick={() => workspace(true)}
        >
          <span className="truncate text-sm font-medium text-foreground" title={title}>
            {title}
          </span>
        </div>
        {button(Maximize2, '打开工作台', () => workspace(true))}
        {button(X, '关闭窗口', () => command('hide'))}
      </header>
    );
  return (
    <header className="flex h-11 shrink-0 select-none items-center gap-0.5 border-b pl-2 text-muted-foreground">
      {button(PanelLeft, '切换导航', toggleRail)}
      <div
        className="flex h-full min-w-0 flex-1 items-center gap-2 px-2"
        onPointerDown={drag}
        onDoubleClick={() => command('maximize')}
      >
        <span className="truncate text-sm font-medium text-foreground" title={title}>
          {title}
        </span>
      </div>
      <Popover
        onOpenChange={(open) => {
          if (!open) {
            setPreview(null);
            paintBackground(saved);
          }
        }}
      >
        <PopoverTrigger asChild>
          <Button variant="ghost" size="icon-sm" aria-label="整体透明度">
            <Contrast />
          </Button>
        </PopoverTrigger>
        <PopoverContent align="end" className="w-56 gap-3 bg-background">
          <div className="flex justify-between text-sm">
            整体透明度 <span className="font-medium tabular-nums">{percent}</span>
          </div>
          <Slider
            min={0}
            max={204}
            step={1}
            value={[opacity]}
            aria-label="整体透明度"
            aria-valuetext={percent}
            disabled={unavailable}
            onValueChange={([value]) => update(value)}
            onValueCommit={([value]) => update(value, true)}
          />
          {unavailable && (
            <output className="text-xs leading-5 text-status-amber">系统无法设置窗口透明度</output>
          )}
        </PopoverContent>
      </Popover>
      {button(Minimize2, '切换到小窗', () => workspace(false))}
      <Separator
        orientation="vertical"
        className="mx-1 data-vertical:h-4 data-vertical:self-center"
      />
      <div className="flex h-full *:h-full *:w-10 *:rounded-none *:focus-visible:ring-inset">
        {button(Minus, '最小化', () => command('minimize'))}
        {button(Square, '最大化或还原', () => command('maximize'))}
        {button(
          X,
          '关闭窗口',
          () => command('hide'),
          undefined,
          'hover:bg-destructive hover:text-primary-foreground',
        )}
      </div>
    </header>
  );
}
