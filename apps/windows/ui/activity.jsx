import { htmlFile } from './preview-files';
import { Fragment, memo, useMemo, useState, useLayoutEffect, useRef } from 'react';
import { activityGroups, browserActions, summarizeActions } from './activity-groups';
import {
  FileText,
  FileCode2,
  FolderOpen,
  Terminal,
  ChevronRight,
  Bot,
  Search,
  Globe,
  Check,
  CircleAlert,
  Brain,
  ArrowUpRight,
  ListChecks,
} from 'lucide-react';
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@atd/ui/components/collapsible';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Button } from '@atd/ui/components/button';
import { Spinner } from '@atd/ui/components/spinner';
import { RichText } from './markdown';
import { MessageImages } from './chat-image';
import { BotAvatar } from './bot-avatar';
import { argsOf } from './activity-state';
import { WorkerTasks } from './swarm-tasks';
import logo from '../brand/128.png';

const kinds = {
  todo_plan: ['更新清单', ListChecks],
  add_tool: ['新增 Piu 工具', ListChecks],
  manage_mcp: ['管理 MCP', Terminal],
  scheduled_task: ['管理定时任务', ListChecks],
  delete_bot: ['删除 Bot', Bot],
  spawn_agent: ['子代理', Bot],
  workflow: ['子代理编排', ListChecks],
  monitor: ['查看成员进度', ListChecks],
  subagent_output: ['获取成员输出', FileText],
  send_message: ['发送成员消息', Bot],
  delete_subagent: ['移除成员', Bot],
  delegate: ['子代理', Bot],
  list_directory: ['列出目录', FolderOpen],
  read_file: ['读取文件', FileText],
  find_files: ['查找文件', Search],
  grep: ['搜索文件内容', Search],
  write_file: ['写入文件', FileText],
  edit_file: ['编辑文件', FileText],
  office_file: ['处理文档', FileText],
  read_tool_page: ['读取更多结果', FileText],
  web_search: ['联网搜索', Globe],
  attach_image: ['附加图片', FileText],
  generate_image: ['生成图片', FileText],
  edit_image: ['编辑图片', FileText],
  browser: ['浏览器', Globe],
  run_terminal: ['运行终端命令', Terminal],
  bash: ['运行终端命令', Terminal],
  powershell: ['运行终端命令', Terminal],
  remember: ['记录偏好', Brain],
  mcp_call: ['调用 MCP', Terminal],
  mcp_tools: ['查询 MCP 工具', Search],
  summary: ['思考', Brain],
  code_mode: ['Code Mode', FileCode2],
  code_wait: ['脚本控制', Terminal],
  batch_read: ['批量读取', ListChecks],
  botflow: ['Bot 编排', ListChecks],
  piu_settings: ['管理 Piu 设置', ListChecks],
  piu_swarm_source: ['读取协作来源', FolderOpen],
  create_document: ['生成文档', FileText],
};
const states = {
  working: '进行中',
  waiting: '等待审批',
  queued: '排队中',
  partial: '部分失败',
  done: '已完成',
  error: '失败',
  skipped: '已跳过',
  stopped: '已停止',
};
export function DocumentCard({ document, openDocument }) {
  const html = htmlFile(document);
  return (
    <Button
      variant="outline"
      className="h-auto w-full max-w-sm justify-start gap-3 rounded-xl p-3 text-left"
      onClick={() => openDocument(document)}
    >
      {html ? (
        <FileCode2 className="size-5 shrink-0 text-status-amber" />
      ) : (
        <FileText className="size-5 text-ring" />
      )}
      <span className="grid min-w-0 gap-1">
        <span className="truncate">{document.name}</span>
        <span className="text-xs font-normal text-muted-foreground">
          {html ? '预览网页' : '查看与编辑'} · {document.body.length.toLocaleString()} 字符
        </span>
      </span>
      <ArrowUpRight className="ml-auto text-muted-foreground" />
    </Button>
  );
}

function LiveSummary({ text }) {
  const viewport = useRef(null);
  useLayoutEffect(() => {
    const node = viewport.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [text]);
  return (
    <ScrollArea viewportRef={viewport} className="max-h-40">
      <div className="wrap-anywhere whitespace-pre-wrap">{text}</div>
    </ScrollArea>
  );
}

function describeStep(step) {
  const [label, Icon] = kinds[step.name] || [step.name, Terminal];
  const args = argsOf(step);
  const child = ['spawn_agent', 'delegate'].includes(step.name);
  const summary = step.name === 'summary';
  const method = summary && step.output?.startsWith('【方法摘要】');
  const batch = step.name === 'batch_read';
  const output = method ? step.output.slice('【方法摘要】'.length) : step.output;
  const title = batch
    ? `共 ${args.calls?.length || 0} 项`
    : summary
      ? output
      : args.role ||
        args.path ||
        args.query ||
        args.tool ||
        args.title ||
        args.name ||
        args.id ||
        (step.name === 'browser' && browserActions[args.action]) ||
        args.action ||
        (step.name === 'powershell' ? 'PowerShell' : step.name === 'bash' ? 'Bash' : '');
  return {
    label,
    Icon,
    args,
    child,
    summary,
    batch,
    output,
    title: typeof title === 'string' ? title : '',
  };
}

const Step = memo(function Step({ step, bots }) {
  const [expanded, setExpanded] = useState(false);
  const { label, Icon, args, child, summary, batch, output, title } = describeStep(step);
  const live = summary && step.state === 'working';
  const errors = batch ? step.steps?.filter((item) => item.state === 'error').length : 0;
  const state =
    step.state === 'done' && errors
      ? errors === step.steps.length
        ? 'error'
        : 'partial'
      : step.state;
  const bot = child && bots?.find((b) => b.name === args.role);
  const detail = batch
    ? null
    : child
      ? args.task || args.question
      : args.code || args.command || args.script || step.input;
  return (
    <details onToggle={(e) => setExpanded(e.currentTarget.open)} className="group/step min-w-0">
      <summary className="flex min-w-0 cursor-pointer list-none items-center gap-2 rounded-lg px-2 py-1.5 text-xs text-muted-foreground hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring">
        <BotAvatar bot={bot} fallback={Icon} className="size-4 shrink-0" />
        <span className="shrink-0 font-medium text-foreground">{label}</span>
        <span
          className={
            summary
              ? 'min-w-0 flex-1 truncate group-open/step:invisible'
              : 'min-w-0 flex-1 truncate'
          }
        >
          {step.state === 'working' &&
          ['run_terminal', 'bash', 'powershell'].includes(step.name) &&
          step.output?.includes('PID ')
            ? step.output
            : title}
        </span>
        {step.state === 'working' ? (
          <Spinner className="size-3.5" />
        ) : state === 'error' || state === 'partial' ? (
          <CircleAlert className="size-3.5 text-destructive" />
        ) : (
          state === 'done' && <Check className="size-3.5" />
        )}
        <span className="shrink-0">{states[state]}</span>
        <ChevronRight className="size-3.5 shrink-0 group-open/step:rotate-90" />
      </summary>
      {expanded && (
        <div className="ml-4 grid min-w-0 gap-2 border-l py-1 pl-3 text-xs leading-5 text-muted-foreground">
          {child && <strong className="text-foreground">子代理任务</strong>}
          {typeof detail === 'string' && detail && (
            <ScrollArea className="max-h-32 rounded-lg bg-muted">
              <pre className="p-2 wrap-anywhere whitespace-pre-wrap">{detail}</pre>
            </ScrollArea>
          )}
          {(child || batch) && !!step.steps?.length && <Activity steps={step.steps} bots={bots} />}
          {child && step.output && (
            <strong className="border-t pt-2 text-foreground">子代理结果</strong>
          )}
          {live ? (
            <LiveSummary text={output} />
          ) : ['attach_image', 'generate_image', 'edit_image'].includes(step.name) &&
            step.state === 'done' ? (
            <span>图片已附在回复中</span>
          ) : step.name === 'browser' && step.state === 'done' && args.action === 'screenshot' ? (
            <MessageImages pictures={[step.output]} />
          ) : (
            (!batch || !step.steps?.length) &&
            step.output && (
              <ScrollArea className="max-h-72">
                {child || step.name === 'summary' ? (
                  <RichText text={output} />
                ) : (
                  <pre className="wrap-anywhere whitespace-pre-wrap">{step.output}</pre>
                )}
              </ScrollArea>
            )
          )}
        </div>
      )}
    </details>
  );
});

export const Activity = memo(function Activity({ steps, bots, indexed }) {
  return (
    <div className="grid min-w-0 grid-cols-1 gap-1" aria-label="执行过程">
      {steps.map((step, i) =>
        step.name === 'member_session' ? null : step.name === 'narration' ? (
          <div
            key={i}
            data-narration={indexed ? i : undefined}
            className="min-w-0 py-1 text-sm leading-6"
          >
            <RichText text={step.output} streaming={false} />
          </div>
        ) : (
          <Step key={i} step={step} bots={bots} />
        ),
      )}
    </div>
  );
});

function ActivityToggle({ current, open, caption }) {
  const { label, Icon, title, summary, args } = current ? describeStep(current) : {};
  const lines = summary && title.trimEnd().split(/\r?\n/);
  const detail = summary
    ? lines.at(-1).trim()
    : args?.path && title === args.path
      ? title.split(/[\\/]/).filter(Boolean).at(-1) || title
      : title;
  const visible = current && (!summary || detail);
  return (
    <CollapsibleTrigger asChild>
      <Button
        variant="ghost"
        size="sm"
        className="reply-toggle max-w-full min-w-0 shrink justify-start gap-1.5 rounded-md px-1 font-normal text-muted-foreground"
        aria-label={
          (open ? '收起' : '展开') +
          '执行过程' +
          (caption ? '，' + caption.title : '') +
          (visible ? '，' + label + ' ' + (summary ? detail : title) : '')
        }
      >
        {caption && (
          <span className="truncate">
            <span className="@sm:hidden">{caption.compact}</span>
            <span className="hidden @sm:inline">{caption.title}</span>
          </span>
        )}
        {visible && (
          <span
            className="reply-action flex min-w-0 items-center gap-1.5 overflow-hidden"
            key={summary ? current.id + ':' + lines.length : current.id}
          >
            <Icon className="size-4" aria-hidden="true" />
            {!summary && <span className="shrink-0 font-medium text-foreground">{label}</span>}
            {detail && <span className="truncate">{detail}</span>}
          </span>
        )}
        <ChevronRight
          className="size-3.5 opacity-80 group-aria-expanded/button:rotate-90 motion-safe:transition-transform"
          aria-hidden="true"
        />
      </Button>
    </CollapsibleTrigger>
  );
}

function ActionGroup({ steps, bots, active, complete, heading, overview }) {
  const [open, setOpen] = useState(false);
  const plan = open && steps.findLast((step) => step.name === 'todo_plan' && step.state === 'done');
  const tasks = plan && argsOf(plan).steps;
  const live =
    active && steps.findLast((step) => step.state === 'working' || step.state === 'waiting');
  const caption = !complete && !live ? summarizeActions(steps, kinds) : null;
  if (!heading && !live && !caption) return null;
  const toggle = steps.length > 0 && (
    <ActivityToggle current={live} caption={caption} open={open} />
  );
  return (
    <Collapsible open={open} onOpenChange={setOpen} className="grid min-w-0 grid-cols-1">
      {heading ? (
        <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
          <div className="flex min-h-7 min-w-0 grow basis-52 items-center gap-2 text-sm font-medium">
            <img src={logo} alt="" className="size-5 shrink-0" />
            <span>Piu</span>
            {toggle}
          </div>
          {overview}
        </div>
      ) : (
        <div className="flex min-w-0">{toggle}</div>
      )}
      <CollapsibleContent className="mt-2 mb-1 ml-2 min-w-0 border-l pl-2">
        {Array.isArray(tasks) && tasks.length > 0 && (
          <WorkerTasks
            worker={{ name: '助手', tasks }}
            state={tasks.every((task) => task.done) ? '已完成' : active ? '进行中' : ''}
          />
        )}
        <Activity steps={steps} bots={bots} indexed={complete} />
      </CollapsibleContent>
    </Collapsible>
  );
}

export const TurnActivity = memo(function TurnActivity({
  index,
  steps,
  bots,
  active,
  complete,
  streaming,
  overview,
}) {
  const groups = useMemo(() => activityGroups(steps), [steps]);
  const live = active && !streaming;
  return (
    <div data-process={index} className="grid min-w-0 grid-cols-1">
      <ActionGroup
        key={complete ? 'complete' : 'first'}
        heading
        steps={complete ? steps : groups[0].actions}
        active={live && groups[0].paragraph == null}
        {...{ bots, overview, complete }}
      />
      {groups[0].paragraph != null && (
        <Collapsible open={!complete}>
          <CollapsibleContent className="reply-progress overflow-hidden" inert={complete}>
            <div className="grid min-w-0 grid-cols-1 gap-2.5 pt-2.5">
              {groups.map(({ actions, paragraph }, i) => (
                <Fragment key={i}>
                  {i > 0 && (
                    <ActionGroup steps={actions} bots={bots} active={live && paragraph == null} />
                  )}
                  {paragraph != null && (
                    <div data-narration={paragraph} className="min-w-0">
                      <RichText
                        text={steps[paragraph].output}
                        streaming={steps[paragraph].state === 'working'}
                      />
                    </div>
                  )}
                </Fragment>
              ))}
            </div>
          </CollapsibleContent>
        </Collapsible>
      )}
    </div>
  );
});
