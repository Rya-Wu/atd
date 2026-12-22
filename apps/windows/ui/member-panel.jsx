import { useState, useLayoutEffect, useRef } from 'react';
import {
  ArrowLeft,
  ArrowUp,
  MessagesSquare,
  Check,
  ChevronRight,
  LockKeyhole,
  CornerDownRight,
} from 'lucide-react';
import { Dialog, DialogContent, DialogTitle } from '@atd/ui/components/dialog';
import { Textarea } from '@atd/ui/components/textarea';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Button } from './hint-button';
import { Activity } from './activity';
import { RichText } from './markdown';
import { MemberIcon } from './member-list';
import { contextFor, memberState } from './member-model';
import { useMemberQuery } from './member-query';

function Status({ member }) {
  return (
    <span className="text-xs text-muted-foreground">
      {memberState(member)} · {member.count} / {member.tasks.length} 步
    </span>
  );
}
function ProgressView({ member, bots, back, chat }) {
  const recent = member.history.findLast((h) => h.kind === 'guidance');
  return (
    <>
      <ScrollArea className="min-h-0">
        <div className="grid gap-2 p-1">
          <h3 className="text-base font-medium wrap-anywhere">{member.task}</h3>
          <Status member={member} />
          <ol className="grid gap-3 py-2">
            {member.tasks.map((step, i) => {
              const current = i === member.current && member.state === 'working';
              return (
                <li key={i} className="flex gap-3">
                  <span
                    className={
                      'grid size-6 shrink-0 place-items-center rounded-full text-xs ' +
                      (step.done
                        ? 'bg-status-green/10 text-status-green'
                        : current
                          ? 'bg-ring/10 text-ring'
                          : 'bg-muted text-muted-foreground')
                    }
                  >
                    {step.done ? <Check size={14} /> : i + 1}
                  </span>
                  <div className="grid min-w-0 gap-1 wrap-anywhere">
                    {step.text}
                    <small className="line-clamp-2 text-muted-foreground">
                      {step.done
                        ? step.summary || '已完成'
                        : current
                          ? '正在执行'
                          : step.state === 'error'
                            ? '失败'
                            : i === member.current
                              ? memberState(member)
                              : '未执行'}
                    </small>
                  </div>
                </li>
              );
            })}
          </ol>
          {member.activity.length > 0 && (
            <details>
              <summary className="cursor-pointer text-xs text-muted-foreground">
                查看执行记录 · {member.activity.length}
              </summary>
              <Activity steps={member.activity} bots={bots} />
            </details>
          )}
          {member.state === 'error' && member.detail && (
            <p className="wrap-anywhere text-destructive">{member.detail}</p>
          )}
          {recent && (
            <Button variant="secondary" className="min-w-0" onClick={chat}>
              <span className="truncate">已收到引导 · {recent.text}</span>
            </Button>
          )}
        </div>
      </ScrollArea>
      <div className="flex items-center justify-between gap-2">
        <Button variant="ghost" onClick={back}>
          <ArrowLeft />
          返回总览
        </Button>
        <Button onClick={chat}>
          <MessagesSquare />
          查看会话
        </Button>
      </div>
    </>
  );
}

function Message({ item, member }) {
  const time = item.at
    ? new Date(item.at * 1000).toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' })
    : '';
  if (item.kind === 'assignment')
    return (
      <section className="grid gap-1 rounded-xl bg-muted p-3 whitespace-pre-wrap">
        <small className="flex items-center gap-1 text-muted-foreground">
          <CornerDownRight size={13} />
          {member.main ? '会话需求' : '主 Agent 分派'} {time}
        </small>
        {item.text}
      </section>
    );
  if (item.role === 'user')
    return (
      <div className="ml-6 grid justify-items-end gap-1">
        <div className="rounded-2xl bg-ring/10 px-3 py-2 whitespace-pre-wrap">{item.text}</div>
        {item.kind === 'guidance' && (
          <small className="text-muted-foreground">
            已送达 · {member.name} {time}
          </small>
        )}
      </div>
    );
  if (item.kind === 'error' || item.role === 'error')
    return <p className="whitespace-pre-wrap text-destructive">{item.text}</p>;
  return (
    <div className="grid min-w-0 gap-1">
      <b className="text-xs font-medium">
        {member.name} <small className="text-muted-foreground">{time}</small>
      </b>
      <RichText text={item.text} />
    </div>
  );
}

function Conversation({
  onMainSteer,
  onMainSend,
  close,
  member,
  bots,
  task,
  back,
  progress,
  post,
  canSteer,
  note,
  setNote,
}) {
  const log = useRef(null),
    input = useRef(null);
  const query = useMemberQuery({
    key: member.key,
    task,
    bot: member.bot || '',
    role: member.name,
    context: contextFor(member),
  });
  const notice = progress?.workerNotices?.[member.id];
  const pending = note?.revision !== undefined;
  const received =
    (pending && note.revision !== member.revision) ||
    (note?.messages !== undefined && query.messages.length > note.messages);
  const rejected =
    pending && !received && notice !== note.notice && notice?.state === 'workerRejected';
  const waiting = pending && !received && !rejected && canSteer;
  const draft = received ? '' : note?.draft || '';
  const disabled = waiting || (!canSteer && query.busy) || !task || !member.key;
  const changed = draft && note.steer !== canSteer;
  function write(value) {
    setNote({ draft: value, steer: canSteer });
  }
  function submit() {
    if (disabled || !draft.trim()) return;
    if (changed) {
      write(draft);
      return;
    }
    if (canSteer && member.main) {
      if (onMainSteer(draft.trim())) write('');
    } else if (canSteer) {
      setNote({ draft, steer: true, revision: member.revision, notice });
      post('steer', draft.trim(), { run: progress.run + ':worker:' + member.id });
    } else {
      if (query.send(draft.trim()))
        setNote({ draft, steer: false, messages: query.messages.length });
    }
    input.current?.focus();
  }
  useLayoutEffect(() => {
    if (log.current) log.current.scrollTop = log.current.scrollHeight;
  }, [member.history.length, query.messages.length]);
  return (
    <>
      <button
        onClick={back}
        className="flex items-center justify-between gap-2 rounded-lg bg-muted px-3 py-2 text-left"
      >
        <Status member={member} />
        <ChevronRight size={14} />
      </button>
      <ScrollArea viewportRef={log} className="min-h-0 flex-1">
        <div className="grid min-w-0 gap-3 p-1 text-sm leading-6 wrap-anywhere">
          {member.history.map((item, i) => (
            <Message key={i} {...{ member, item }} />
          ))}
          {!!member.activity.length && (
            <details>
              <summary className="cursor-pointer text-xs text-muted-foreground">
                查看执行记录 · {member.activity.length}
              </summary>
              <Activity steps={member.activity} bots={bots} />
            </details>
          )}
          {query.messages.length > 0 && (
            <small className="border-t pt-2 text-muted-foreground">
              {member.main ? '本会话内该 Bot 的独立追问' : '独立追问 · 不改变原任务'}
            </small>
          )}
          {query.messages.map((item, i) => (
            <Message key={i} {...{ member, item }} />
          ))}
          {!canSteer && query.busy && <output className="text-muted-foreground">正在处理…</output>}
        </div>
      </ScrollArea>
      <div className="grid gap-2">
        {waiting && (
          <output className="text-xs text-muted-foreground">正在等待当前步骤接收引导…</output>
        )}
        {(rejected || query.error) && (
          <p role="alert" className="text-xs wrap-anywhere text-destructive">
            {rejected ? notice.text : query.error}
          </p>
        )}
        {changed && (
          <output className="text-xs text-status-amber">
            任务状态已变化，请确认发送方式。再次点击后发送。
          </output>
        )}
        <div className="grid min-w-0 gap-1 rounded-xl border p-2 focus-within:border-ring">
          <Textarea
            ref={input}
            rows={2}
            maxLength={2048}
            value={draft}
            readOnly={disabled}
            aria-label={(canSteer ? '引导' : '追问') + member.name}
            placeholder={canSteer ? '给当前任务补充要求…' : '就本次执行记录追问…'}
            className="max-h-36 min-h-12 border-0 bg-transparent shadow-none focus-visible:ring-0"
            onChange={(e) => write(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
                e.preventDefault();
                e.stopPropagation();
                submit();
              }
            }}
          />
          <div className="flex min-w-0 items-center gap-1 text-xs text-muted-foreground">
            <LockKeyhole size={12} />
            <span className="min-w-0 flex-1 truncate">
              {!member.key
                ? '旧记录缺少会话标识'
                : canSteer
                  ? '仅引导 ' + member.name + ' · 更新当前任务'
                  : '只读追问'}
            </span>
            {!canSteer && onMainSend && (
              <Button
                size="xs"
                variant="secondary"
                disabled={disabled || !draft.trim()}
                onClick={() => {
                  if (onMainSend(draft.trim(), contextFor(member))) {
                    write('');
                    close();
                  }
                }}
              >
                在主会话执行
              </Button>
            )}
            <Button
              size="icon-sm"
              aria-label={canSteer ? '发送引导' : '发送追问'}
              disabled={disabled || !draft.trim()}
              onClick={submit}
            >
              <ArrowUp />
            </Button>
          </div>
        </div>
      </div>
    </>
  );
}

export function MemberPanel({
  member,
  bots,
  back,
  close,
  progress,
  post,
  busy,
  approval,
  ...props
}) {
  const [chat, talk] = useState(false);
  const canSteer = Boolean(
    (!member.main || props.onMainSteer) &&
    member.canSteer &&
    busy &&
    !approval &&
    progress?.state === 'running' &&
    !!progress.run &&
    progress.run === member.graph?.run,
  );
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v) close();
      }}
    >
      <DialogContent
        className={chat ? 'member-thread flex max-w-lg flex-col gap-3' : 'flex flex-col gap-4'}
        onEscapeKeyDown={(e) => {
          if (chat) {
            e.preventDefault();
            talk(false);
          }
        }}
      >
        <DialogTitle className="flex min-w-0 items-center gap-2 pr-6">
          {chat && (
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label="返回进度"
              onClick={() => talk(false)}
            >
              <ArrowLeft />
            </Button>
          )}
          <MemberIcon member={member} bots={bots} />
          <span className="grid min-w-0">
            <b className="truncate text-sm">{member.name}</b>
            <small className="truncate text-xs font-normal text-muted-foreground">
              {member.bot ? 'Bot' : '子代理'} · {member.task}
            </small>
          </span>
        </DialogTitle>
        {chat ? (
          <Conversation
            {...{ member, bots, progress, post, canSteer, close, ...props }}
            back={() => talk(false)}
          />
        ) : (
          <ProgressView {...{ member, bots, back }} chat={() => talk(true)} />
        )}
      </DialogContent>
    </Dialog>
  );
}
