import { CheckCircle2, Circle, CircleDot, Send } from 'lucide-react';
import { Button } from './hint-button';
import { Input } from '@atd/ui/components/input';
import { Progress } from '@atd/ui/components/progress';
import { ScrollArea } from '@atd/ui/components/scroll-area';

function Guidance({ worker, progress, post, note, setNote }) {
  const notice = progress.workerNotices?.[worker.id];
  const pending = note?.run === progress.run && note?.revision !== undefined;
  const received = pending && note.revision !== worker.revision;
  const rejected =
    pending && !received && notice !== note.notice && notice?.state === 'workerRejected';
  const waiting = pending && !received && !rejected;
  const text = received ? '' : note?.draft || '';
  function send() {
    if (waiting || !text.trim()) return;
    setNote({ draft: text, run: progress.run, revision: worker.revision, notice });
    post('steer', text.trim(), { run: progress.run + ':worker:' + worker.id });
  }
  return (
    <div className="grid min-w-0 gap-1.5">
      <div className="flex min-w-0 items-center gap-2">
        <Input
          aria-label={'给' + worker.name + '补充要求'}
          placeholder={'引导' + worker.name + '调整方向'}
          maxLength={2048}
          readOnly={!!waiting}
          value={text}
          onChange={(event) => {
            setNote({ draft: event.target.value });
          }}
          onKeyDown={(event) => {
            if (event.key !== 'Enter' || event.nativeEvent.isComposing) return;
            event.preventDefault();
            event.stopPropagation();
            send();
          }}
        />
        <Button
          disabled={!!waiting || !text.trim()}
          onClick={send}
          size="icon"
          aria-label="发送给当前 Bot"
          title="发送给当前 Bot"
        >
          <Send />
        </Button>
      </div>
      {rejected ? (
        <span role="alert" className="text-xs text-destructive">
          {notice.text}
        </span>
      ) : waiting ? (
        <output className="text-xs text-muted-foreground">等待当前步骤结束后应用…</output>
      ) : null}
    </div>
  );
}

export function WorkerTasks({ worker, state, active, progress, post, note, setNote }) {
  const tasks = worker.tasks?.length
    ? worker.tasks
    : [{ text: worker.task, done: worker.state === 'done' }];
  const count = tasks.filter((task) => task.done).length;
  const current = worker.state === 'working' && active ? tasks.findIndex((task) => !task.done) : -1;
  return (
    <div className="grid min-w-0 gap-2.5 rounded-xl border p-3">
      <div className="flex flex-wrap items-center gap-2">
        <b className="font-medium">任务清单</b>
        <span className="text-xs text-muted-foreground">{state}</span>
        <span className="ml-auto text-xs text-muted-foreground tabular-nums">
          {count} / {tasks.length}
        </span>
      </div>
      {worker.task && !tasks.some((task) => task.text === worker.task) && (
        <p className="text-xs leading-5 wrap-anywhere text-muted-foreground">{worker.task}</p>
      )}
      <Progress
        value={(100 * count) / tasks.length}
        aria-label={worker.name + '的任务进度'}
        aria-valuetext={count + ' 项已完成，共 ' + tasks.length + ' 项'}
        className="h-1.5"
      />
      <ScrollArea className="max-h-44">
        <ol className="grid gap-1.5">
          {tasks.map((task, i) => {
            const Icon = task.done ? CheckCircle2 : current === i ? CircleDot : Circle;
            return (
              <li
                key={i}
                aria-current={current === i ? 'step' : undefined}
                className="flex min-w-0 items-start gap-2 leading-5 text-muted-foreground aria-[current=step]:text-foreground"
              >
                <Icon className="mt-0.5 size-4 shrink-0" />
                <span className="sr-only">{task.done ? '已完成' : '待办'}</span>
                <span className="min-w-0 wrap-anywhere">{task.text}</span>
              </li>
            );
          })}
        </ol>
      </ScrollArea>
      {worker.guidance && (
        <ScrollArea className="max-h-24 border-l-2 pl-2 text-xs leading-5 wrap-anywhere whitespace-pre-wrap text-muted-foreground">
          {worker.guidance.trim()}
        </ScrollArea>
      )}
      {active && <Guidance {...{ worker, progress, post, note, setNote }} />}
    </div>
  );
}
