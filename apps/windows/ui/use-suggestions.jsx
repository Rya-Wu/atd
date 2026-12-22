import { captureActions } from './quick-actions';
import { BotAvatar } from './bot-avatar';
import { useLayoutEffect, useState, useRef } from 'react';
import { Command, CommandList, CommandItem, CommandShortcut } from '@atd/ui/components/command';
import {
  Archive,
  CornerDownLeft,
  Target,
  ScanText,
  Sparkles,
  SquarePen,
  Workflow,
} from 'lucide-react';
function commands({
  skills,
  userCommands = [],
  flows = [],
  bot,
  bots,
  switchBot,
  edit,
  task,
  compact,
  post,
  go,
}) {
  return [
    ['goal', '长任务目标', Target, () => edit('/goal ')],
    ['swarm', '蜂群协作', Workflow, () => edit('/swarm ')],
    ...flows.map((f) => [f.cmd, f.name, Workflow, () => edit('/' + f.cmd + ' ')]),
    ...bots
      .filter((b) => b.id || bot.id)
      .map((b) => ['@' + b.name, 'Bot', null, () => switchBot(b), b]),
    ...(bot.id
      ? []
      : userCommands
          .filter((name) => name !== 'goal')
          .map((name) => [name, '快捷指令', Sparkles, () => edit('/' + name + ' ')])),
    ...skills
      .filter((s) => s !== 'goal' && (!bot.id || bot.skills.includes(s)))
      .map((s) => [s, 'SKILL', Sparkles, () => edit('/' + s + ' ')]),
    ['ocr', '截图识字', ScanText, () => post('region', 'extract')],
    ...captureActions,
    ['new', '新对话', SquarePen, () => go(-1)],
    ...(task ? [['compact', '压缩对话', Archive, compact]] : []),
  ];
}

export function useSuggestions(props) {
  const { draft, launcher, edit, input, popup, modal, blocked, question } = props;
  const [index, highlight] = useState(0);
  const [dismissed, dismiss] = useState(false);
  const root = useRef(null);
  const active =
    !dismissed &&
    (!blocked || props.canQueue) &&
    !popup &&
    !modal &&
    !question &&
    /^\/[^\s/]*$/.test(draft);
  // Preserve the exact wire command in draft, including while navigating between conversations.
  const selected =
    draft.startsWith('/') &&
    commands(props).find(
      ([name, , Icon]) =>
        Icon &&
        draft.startsWith('/' + name + ' ') &&
        (name === 'goal' ||
          name === 'swarm' ||
          props.flows?.some((f) => f.cmd === name) ||
          props.skills.includes(name) ||
          props.userCommands?.includes(name)),
    );
  const prefix = selected ? '/' + selected[0] + ' ' : '';
  const filter = active ? draft.slice(1).toLocaleLowerCase() : '';
  const matches = active
    ? commands(props).filter(([name, title]) =>
        (name + ' ' + title).toLocaleLowerCase().includes(filter),
      )
    : [];
  const current = index < matches.length ? index : 0;

  useLayoutEffect(() => {
    const field = input.current;
    const el = root.current;
    if (!field || !el) return;
    const list = el.querySelector('[cmdk-list]');
    const item = el.querySelectorAll('[cmdk-item]')[current];
    if (list) field.setAttribute('aria-controls', list.id);
    if (item) {
      field.setAttribute('aria-activedescendant', item.id);
      item.scrollIntoView({ block: 'nearest' });
    }
    return () => {
      field.removeAttribute('aria-controls');
      field.removeAttribute('aria-activedescendant');
    };
  }, [current, active, input, draft]);
  useLayoutEffect(() => {
    const el = root.current;
    if (!el || launcher) return;
    const parent = el.parentElement;
    function position() {
      el.style.setProperty(
        '--slash-height',
        Math.max(
          64,
          parent.getBoundingClientRect().top -
            (document.querySelector('[data-window] header')?.getBoundingClientRect().bottom || 0) -
            22,
        ) + 'px',
      );
    }
    position();
    const obs = new ResizeObserver(position);
    obs.observe(parent.closest('footer'));
    obs.observe(document.body);
    return () => obs.disconnect();
  }, [active, launcher]);
  function select(row) {
    if (!row) return;
    const capture = captureActions.find((item) => item === row);
    const action = row[4]
      ? { bot: row[4] }
      : row[0] === 'compact'
        ? 'compact'
        : row[0] === 'ocr' || capture
          ? { capture: row[0] === 'ocr' ? 'extract' : row[0] }
          : null;
    if (props.canQueue && action) props.enqueue('/' + row[0], action);
    else {
      edit('');
      row[3]();
    }
    dismiss(true);
  }
  function navigate(e) {
    if (!active) return false;
    if (e.key === 'Escape') {
      e.preventDefault();
      dismiss(true);
      return true;
    }
    if (e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (matches.length)
        highlight((current + (e.key === 'ArrowDown' ? 1 : -1) + matches.length) % matches.length);
      return true;
    }
    if ((e.key === 'Enter' || e.key === 'Tab') && matches.length) {
      e.preventDefault();
      select(matches[current]);
      return true;
    }
    return false;
  }
  return {
    navigate,
    token: selected && {
      title: ['swarm', 'goal'].includes(selected[0]) ? selected[1] : selected[0],
      Icon: selected[2],
    },
    value: draft.slice(prefix.length),
    remove() {
      edit(draft.slice(prefix.length));
      input.current?.focus();
    },
    change(text) {
      dismiss(false);
      highlight(0);
      edit(prefix + text);
    },
    close: () => dismiss(true),
    reopen: () => dismiss(false),
    panel: active && (
      <Command
        ref={root}
        shouldFilter={false}
        value={matches[current]?.[0] || ''}
        onValueChange={(value) =>
          highlight(
            Math.max(
              0,
              matches.findIndex(([name]) => name === value),
            ),
          )
        }
        className={
          launcher
            ? 'mb-1 h-auto rounded-xl border surface-glass'
            : 'slash-options absolute bottom-full left-1 z-20 h-auto w-80 max-w-full rounded-2xl border surface-glass'
        }
        onMouseDown={(e) => e.preventDefault()}
      >
        <CommandList className={launcher ? 'max-h-52' : 'slash-list'} aria-label="命令与技能">
          {matches.length === 0 && (
            <p className="p-3 text-xs text-muted-foreground">没有匹配的命令</p>
          )}
          {matches.map(([name, title, Icon, , selectedBot], i) => (
            <CommandItem
              key={name}
              value={name}
              onSelect={() => {
                select(matches[i]);
                input.current?.focus();
              }}
            >
              {selectedBot ? (
                <BotAvatar bot={selectedBot} className="size-4" />
              ) : (
                <Icon className="size-4 shrink-0 text-muted-foreground" />
              )}
              <span className="truncate font-medium">
                {selectedBot ? selectedBot.name : '/' + name}
              </span>
              <CommandShortcut className="ml-auto flex shrink-0 items-center gap-2 tracking-normal">
                {title}
                {i === current && (
                  <CornerDownLeft className="size-3.5 shrink-0 text-muted-foreground" />
                )}
              </CommandShortcut>
            </CommandItem>
          ))}
        </CommandList>
      </Command>
    ),
  };
}
