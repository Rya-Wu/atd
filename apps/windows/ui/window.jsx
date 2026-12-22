import { useEffect, useState } from 'react';
import { query } from './bridge';
import {
  GitBranch,
  Contrast,
  Minus,
  PanelLeft,
  Square,
  Maximize2,
  Minimize2,
  X,
} from 'lucide-react';
import { Button } from './hint-button';
import { Popover, PopoverContent, PopoverTrigger } from '@atd/ui/components/popover';
import { Slider } from '@atd/ui/components/slider';
import logo from '../brand/128.png';

export function ResizeHandles({ post }) {
  return (
    <div
      className="window-resize"
      aria-hidden="true"
      onPointerDown={(event) => {
        const direction = event.target.dataset.edge;
        if (!direction || event.button !== 0 || !event.isPrimary) return;
        event.preventDefault();
        event.stopPropagation();
        post('window', 'resize', { direction });
      }}
    >
      {['nw', 'n', 'ne', 'w', 'e', 'sw', 's', 'se'].map((edge) => (
        <span key={edge} data-edge={edge} />
      ))}
    </div>
  );
}

function WorkspaceBranch({ id, task }) {
  const [name, setName] = useState('');
  useEffect(() => {
    let cancel;
    function refresh() {
      if (document.hidden || cancel) return;
      cancel = query('workspaceBranch', id, ({ info, error }) => {
        cancel = null;
        setName(error ? '' : info);
      });
    }
    refresh();
    const timer = setInterval(refresh, 30000);
    window.addEventListener('focus', refresh);
    document.addEventListener('visibilitychange', refresh);
    return () => {
      clearInterval(timer);
      window.removeEventListener('focus', refresh);
      document.removeEventListener('visibilitychange', refresh);
      cancel?.();
    };
  }, [id, task]);
  return name ? (
    <span
      className="ml-2 inline-flex max-w-2/5 min-w-0 shrink-0 items-center gap-1.5 text-xs font-normal text-muted-foreground"
      title={'Git 分支 · ' + name}
    >
      <GitBranch className="size-3.5 shrink-0" />
      <bdi className="truncate">{name}</bdi>
    </span>
  ) : null;
}

export function ConversationHeader({ title, workspaceId, task }) {
  return (
    <header className="flex h-9 min-w-0 shrink-0 items-center px-4 select-none">
      <h1 className="truncate text-sm font-medium" title={title}>
        {title}
      </h1>
      {workspaceId && <WorkspaceBranch key={workspaceId} id={workspaceId} task={task} />}
    </header>
  );
}

export function WindowBar({
  post,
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
  const brand = (
    <div
      className="flex h-full shrink-0 items-center gap-2 px-2 text-sm font-semibold text-foreground"
      onPointerDown={drag}
      onDoubleClick={() => (large ? command('maximize') : workspace(true))}
    >
      <img src={logo} alt="Piu" draggable={false} className="size-5" />
      <span aria-hidden="true" className="hidden sm:inline">
        Piu
      </span>
    </div>
  );
  if (!large)
    return (
      <header className="flex h-9 shrink-0 items-center gap-1 px-2 text-muted-foreground select-none">
        {brand}
        <div
          className="h-full flex-1 cursor-move"
          onPointerDown={drag}
          onDoubleClick={() => workspace(true)}
        />
        {button(Maximize2, '打开工作台', () => workspace(true))}
        {button(X, '关闭窗口', () => command('hide'))}
      </header>
    );
  return (
    <header className="flex h-11 shrink-0 items-center gap-0.5 pl-2 text-muted-foreground select-none">
      {brand}
      {button(PanelLeft, '切换导航', toggleRail)}
      <div
        className="h-full flex-1"
        onPointerDown={drag}
        onDoubleClick={() => command('maximize')}
      />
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
      <div className="ml-3 flex h-full *:h-full *:w-10 *:rounded-none *:focus-visible:ring-inset">
        {button(Minus, '最小化到托盘', () => command('minimize'))}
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
