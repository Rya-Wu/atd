import { Bot, Users, ChevronDown, ChevronRight } from 'lucide-react';
import { Popover, PopoverContent, PopoverTrigger } from '@atd/ui/components/popover';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Progress } from '@atd/ui/components/progress';
import { Button } from './hint-button';
import { BotAvatar } from './bot-avatar';
import { memberState } from './member-model';

export function MemberIcon({ member, bots }) {
  return (
    <span
      className={
        member.bot
          ? 'grid size-8 shrink-0 place-items-center rounded-xl bg-ring/10 text-ring'
          : 'grid size-8 shrink-0 place-items-center rounded-xl bg-muted text-muted-foreground'
      }
    >
      <BotAvatar
        bot={bots.find((b) => b.name === member.bot)}
        fallback={member.bot ? Bot : Users}
        className="size-4"
      />
    </span>
  );
}

export function MemberList({ members, bots, onSelect, open, show }) {
  const groups = [members.filter((m) => m.bot), members.filter((m) => !m.bot)];
  const count = new Set(groups[0].map((m) => m.bot)).size;
  return (
    <Popover open={open} onOpenChange={show}>
      <PopoverTrigger asChild>
        <Button
          size="sm"
          variant="ghost"
          className="ml-auto text-xs data-[state=open]:bg-ring/10 data-[state=open]:text-ring"
        >
          {count > 0 && (
            <>
              <Bot />
              {count} 个 Bot
            </>
          )}
          {groups[1].length > 0 && (
            <>
              <Users />
              {groups[1].length} 个子代理
            </>
          )}
          <ChevronDown className="size-3.5" />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-80 gap-0 rounded-2xl p-1.5">
        <ScrollArea className="max-h-96">
          {groups.map((group, index) =>
            !group.length ? null : (
              <section key={index} className="py-1">
                <h4 className="px-2 py-1.5 text-xs font-medium text-muted-foreground">
                  {index
                    ? '子代理 · ' + group.length
                    : 'Bot · ' +
                      count +
                      (count !== group.length ? ' · ' + group.length + ' 项任务' : '')}
                </h4>
                {group.map((m) => (
                  <button
                    key={m.idKey}
                    className="flex w-full min-w-0 items-center gap-2 rounded-xl p-2 text-left hover:bg-muted"
                    onClick={() => {
                      show(false);
                      onSelect(m.idKey);
                    }}
                  >
                    <MemberIcon member={m} bots={bots} />
                    <span className="grid min-w-0 flex-1 gap-1">
                      <span className="flex items-center gap-1">
                        <b className="truncate text-sm font-medium">{m.name}</b>
                        <span
                          className={
                            'ml-auto shrink-0 text-xs ' +
                            (m.state === 'done'
                              ? 'text-status-green'
                              : m.state === 'error'
                                ? 'text-destructive'
                                : 'text-ring')
                          }
                        >
                          {memberState(m)} · {m.count}/{m.tasks.length}
                        </span>
                      </span>
                      <span className="truncate text-xs text-muted-foreground">
                        {m.state === 'working' ? m.tasks[m.current]?.text || m.task : m.task}
                      </span>
                      <Progress
                        className={m.state === 'done' ? 'member-done h-1' : 'member-running h-1'}
                        value={(m.count * 100) / m.tasks.length}
                        aria-label={m.name + '的进度'}
                      />
                    </span>
                    <ChevronRight className="size-4 text-muted-foreground" />
                  </button>
                ))}
              </section>
            ),
          )}
        </ScrollArea>
      </PopoverContent>
    </Popover>
  );
}
