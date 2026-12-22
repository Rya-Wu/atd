import { conversationTitle } from './conversation-title';
import { messageAge, useMessageClock } from './message-time';
import { Badge } from '@atd/ui/components/badge';
import { memo, useMemo, useState } from 'react';
import {
  ChevronRight,
  FolderPlus,
  Folder,
  Plus,
  Archive,
  ArchiveRestore,
  Bot,
  Clock3,
  Pencil,
  Search,
  Settings2,
  SquarePen,
} from 'lucide-react';
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@atd/ui/components/collapsible';
import { Button } from './hint-button';
import { Input } from '@atd/ui/components/input';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import {
  ContextMenu,
  ContextMenuTrigger,
  ContextMenuContent,
  ContextMenuItem,
} from '@atd/ui/components/context-menu';

function selectTitle(node) {
  node?.focus();
  node?.select();
}
const dotColors = {
  回复中: 'bg-status-blue',
  待审批: 'bg-status-orange',
  已完成: 'bg-status-green',
};

export function ConversationStatus({ status }) {
  return (
    <span className="flex size-2 shrink-0 items-center" title={status}>
      {dotColors[status] && <span className={'size-full rounded-full ' + dotColors[status]} />}
      {status && <span className="sr-only">{status}</span>}
    </span>
  );
}

export const MessageTime = memo(function MessageTime({ at, now }) {
  if (!Number.isFinite(at) || at <= 0) return null;
  const date = new Date(at * 1000);
  if (!Number.isFinite(date.getTime())) return null;
  return (
    <time
      className="shrink-0 text-xs font-normal whitespace-nowrap text-muted-foreground tabular-nums"
      dateTime={date.toISOString()}
      title={'最新消息 · ' + date.toLocaleString()}
    >
      <span className="sr-only">最新消息 </span>
      {messageAge(now - at)}
    </time>
  );
});

function HistoryRow({
  status,
  messageAt,
  now,
  automated,
  title,
  selected,
  archived,
  blocked,
  canBrowse,
  select,
  action,
}) {
  const [editing, edit] = useState(false);
  const Icon = archived ? ArchiveRestore : Archive;
  const label = archived ? '恢复对话' : '归档';
  const toggleArchive = () => action(archived ? 'restore' : 'archive');
  if (editing)
    return (
      <Input
        ref={selectTitle}
        aria-label="新标题"
        className="text-sm"
        defaultValue={title}
        maxLength={80}
        onBlur={(e) => {
          edit(false);
          const next = e.currentTarget.value.trim();
          if (next && next !== title) action('rename', next);
        }}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing || e.keyCode === 229) return;
          if (e.key === 'Escape' || e.key === 'Enter') {
            e.preventDefault();
            if (e.key === 'Escape') e.currentTarget.value = title;
            e.currentTarget.blur();
          }
        }}
      />
    );
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div className="conversation-row flex min-w-0 items-center gap-1 rounded-xl pr-1 hover:bg-sidebar-accent">
          <button
            className="flex min-h-9 min-w-0 flex-1 items-center gap-1.5 py-1 pl-0.5 text-left text-sm disabled:opacity-50"
            aria-current={selected ? 'page' : undefined}
            aria-keyshortcuts="F2"
            disabled={blocked && !canBrowse}
            title={status ? title + ' · ' + status : title}
            onClick={select}
            onKeyDown={(event) => {
              if (event.key !== 'F2' || event.nativeEvent.isComposing) return;
              event.preventDefault();
              edit(true);
            }}
          >
            <ConversationStatus status={status} />
            <span className="flex min-w-0 flex-1 flex-col">
              <span className="truncate">{title}</span>
              {(automated || !!messageAt) && (
                <span className="flex items-center gap-1.5">
                  {automated && (
                    <Badge variant="status" tone="blue" className="px-1.5">
                      自动化
                    </Badge>
                  )}
                  <MessageTime at={messageAt} now={now} />
                </span>
              )}
            </span>
          </button>
          <Button
            size="icon-xs"
            variant="ghost"
            aria-label={label + ' · ' + title}
            title={label}
            className="text-muted-foreground"
            onClick={toggleArchive}
          >
            <Icon />
          </Button>
        </div>
      </ContextMenuTrigger>
      <ContextMenuContent onCloseAutoFocus={(event) => event.preventDefault()}>
        <ContextMenuItem onSelect={() => edit(true)}>
          <Pencil />
          重命名
        </ContextMenuItem>
        <ContextMenuItem onSelect={toggleArchive}>
          <Icon />
          {label}
        </ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  );
}
export function Sidebar({
  spaces,
  collapsed,
  collapse,
  startSpace,
  jobs,
  archivedJobs = [],
  historyAction,
  canPark,
  canBrowse,
  turnStates,
  task,
  go,
  blocked,
  show,
}) {
  const [renaming, rename] = useState(null);
  const [search, filter] = useState('');
  const [archived, archive] = useState(false);
  const [onlyPending, filterPending] = useState(false);
  const now = useMessageClock();
  const waiting = [...jobs, ...archivedJobs].filter(
    ([, key]) => turnStates[key] === '待审批',
  ).length;
  const pending = onlyPending && waiting > 0;
  const groups = useMemo(() => {
    const query = search.trim().toLocaleLowerCase();
    const bySpace = new Map();
    (pending ? [...jobs, ...archivedJobs] : archived ? archivedJobs : jobs).forEach(
      ([raw, key], index) => {
        if (pending && turnStates[key] !== '待审批') return;
        const { title, automated } = conversationTitle(raw, key, spaces);
        if (
          query &&
          !raw.toLocaleLowerCase().includes(query) &&
          !(automated && '自动化'.includes(query))
        )
          return;
        const space = spaces.threads?.[key] || '';
        if (!bySpace.has(space)) bySpace.set(space, []);
        bySpace.get(space).push({ title, key, index, automated });
      },
    );
    return [...spaces.items, { id: '', name: '普通对话' }]
      .map((space) => ({ ...space, rows: bySpace.get(space.id) || [] }))
      .filter((space) => space.rows.length || (!pending && !archived && !query));
  }, [archived, archivedJobs, jobs, search, spaces, pending, turnStates]);
  function neighbors(id) {
    const keys = groups
      .filter((group) => pending || !spaces.items.length || !collapsed[group.id])
      .flatMap((group) =>
        group.rows.filter((row) => row.index < jobs.length).map((row) => row.key),
      );
    const at = keys.indexOf(id);
    return [...keys.slice(at + 1), ...keys.slice(0, at).reverse()];
  }
  const Toggle = archived ? ArchiveRestore : Archive;
  const toggleLabel = archived ? '返回最近对话' : '查看已归档';
  return (
    <aside className="flex h-full min-h-0 w-full shrink-0 flex-col bg-sidebar">
      <ScrollArea className="flex-1" viewportClassName="isolate" barInset="flush" gutter="none">
        <nav aria-label="工作台" className="grid min-w-0 gap-0.5 px-2 py-1">
          <Button
            variant="ghost"
            className="justify-start gap-2"
            disabled={blocked && !canBrowse}
            onClick={() => go(-1)}
          >
            <SquarePen />
            新对话
          </Button>
          {[
            [Bot, 'Bot'],
            [Clock3, '自动化'],
          ].map(([Icon, title]) => (
            <Button
              key={title}
              className="justify-start gap-2"
              variant="ghost"
              disabled={blocked && !(canBrowse && title === 'Bot')}
              onClick={() => show(title)}
            >
              <Icon />
              {title}
            </Button>
          ))}
        </nav>
        <div className="sticky top-0 z-10 grid gap-1.5 bg-sidebar px-3 pt-3 pb-2">
          <div className="flex items-center justify-between pl-1.5 text-xs font-medium text-muted-foreground">
            <span className="mr-auto">{archived ? '已归档' : '最近对话'}</span>
            <Button
              variant="ghost"
              size="icon-xs"
              title="新增工作区"
              aria-label="新增工作区"
              disabled={blocked}
              onClick={() => startSpace('add')}
            >
              <FolderPlus />
            </Button>
            <Button
              variant="ghost"
              size="icon-xs"
              title={toggleLabel}
              aria-label={toggleLabel}
              onClick={() => {
                filterPending(false);
                archive(!archived);
                filter('');
              }}
            >
              <Toggle />
            </Button>
          </div>
          {waiting > 0 && (
            <Button
              variant={pending ? 'secondary' : 'ghost'}
              size="sm"
              aria-pressed={pending}
              onClick={() => {
                filterPending(!pending);
                filter('');
                collapse({});
              }}
            >
              {pending ? '返回全部会话' : '待审批 · ' + waiting}
            </Button>
          )}
          <div className="relative flex items-center">
            <Search className="pointer-events-none absolute left-2.5 size-3.5 text-muted-foreground" />
            <Input
              id="atd-search"
              aria-label="搜索对话"
              placeholder={archived ? '搜索已归档…' : '搜索最近对话…'}
              className="pl-8 text-xs"
              value={search}
              onChange={(e) => {
                filter(e.target.value);
                if (e.target.value) collapse({});
              }}
              onKeyDown={(e) => {
                if (e.key === 'Escape' && search) {
                  e.preventDefault();
                  filter('');
                }
              }}
            />
          </div>
        </div>
        <div className="grid min-w-0 gap-1 px-2 pb-2">
          {groups.map((group) => (
            <Collapsible
              key={group.id}
              className="grid min-w-0 gap-0.5"
              open={pending || !spaces.items.length || !collapsed[group.id]}
              onOpenChange={(open) => collapse((prev) => ({ ...prev, [group.id]: !open }))}
            >
              {spaces.items.length > 0 && (
                <div className="group/project flex min-w-0 items-center gap-0.5">
                  {renaming === group.id ? (
                    <Input
                      ref={selectTitle}
                      defaultValue={group.name}
                      maxLength={100}
                      aria-label="工作区名称"
                      onBlur={() => rename(null)}
                      onKeyDown={(event) => {
                        if (event.nativeEvent.isComposing) return;
                        if (event.key === 'Escape') rename(null);
                        if (event.key === 'Enter' && event.currentTarget.value.trim()) {
                          startSpace('rename', group.id, event.currentTarget.value.trim());
                          rename(null);
                        }
                      }}
                    />
                  ) : (
                    <ContextMenu>
                      <ContextMenuTrigger asChild disabled={!group.id || blocked}>
                        <CollapsibleTrigger asChild>
                          <Button
                            variant="ghost"
                            size="sm"
                            className="group min-w-0 flex-1 justify-start gap-1 px-1.5 text-xs text-muted-foreground aria-pressed:text-foreground"
                            aria-pressed={
                              (task ? spaces.threads?.[task] || '' : spaces.selected) === group.id
                            }
                            title={group.folder || group.name}
                          >
                            <ChevronRight className="size-3 shrink-0 transition-transform group-aria-expanded:rotate-90" />
                            <Folder className="size-3.5 shrink-0" />
                            <span className="truncate">{group.name}</span>
                            <span className="ml-auto text-xs text-muted-foreground">
                              {group.rows.length}
                            </span>
                          </Button>
                        </CollapsibleTrigger>
                      </ContextMenuTrigger>
                      <ContextMenuContent onCloseAutoFocus={(e) => e.preventDefault()}>
                        <ContextMenuItem onSelect={() => rename(group.id)}>重命名</ContextMenuItem>
                        <ContextMenuItem
                          variant="destructive"
                          onSelect={() => startSpace('delete', group.id, group.name)}
                        >
                          删除工作区
                        </ContextMenuItem>
                      </ContextMenuContent>
                    </ContextMenu>
                  )}
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    disabled={blocked && !canPark}
                    title={group.name + ' · 新建对话'}
                    aria-label={group.name + ' · 新建对话'}
                    onClick={() => {
                      archive(false);
                      filter('');
                      collapse((prev) => ({ ...prev, [group.id]: false }));
                      startSpace('select', group.id);
                    }}
                  >
                    <Plus />
                  </Button>
                </div>
              )}
              <CollapsibleContent
                className={
                  spaces.items.length ? 'grid min-w-0 gap-0.5 pl-3' : 'grid min-w-0 gap-0.5'
                }
              >
                {group.rows.map(({ title, key, index, automated }) => (
                  <HistoryRow
                    key={key}
                    title={title}
                    messageAt={spaces.messageTimes?.[key]}
                    now={now}
                    automated={automated}
                    archived={pending ? index >= jobs.length : archived}
                    canBrowse={canBrowse}
                    status={turnStates[key]}
                    blocked={blocked}
                    selected={task === key}
                    select={() =>
                      pending
                        ? index >= jobs.length
                          ? go('archive', index - jobs.length)
                          : go(index)
                        : archived
                          ? go('archive', index)
                          : go(index)
                    }
                    action={(op, value) =>
                      historyAction(op, key, value, op === 'archive' ? neighbors(key) : [])
                    }
                  />
                ))}
              </CollapsibleContent>
            </Collapsible>
          ))}
          {!groups.some((group) => group.rows.length) && (
            <p className="p-2 text-xs text-muted-foreground">
              {search ? '没有匹配的对话' : archived ? '暂无归档对话' : '暂无最近对话'}
            </p>
          )}
        </div>
      </ScrollArea>
      <div className="p-2">
        <Button variant="ghost" className="w-full justify-start gap-2" onClick={() => show('设置')}>
          <Settings2 />
          设置
        </Button>
      </div>
    </aside>
  );
}
