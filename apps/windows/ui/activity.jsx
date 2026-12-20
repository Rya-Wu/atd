import { htmlFile } from './preview-files';
import { memo, useState, useLayoutEffect, useRef } from 'react';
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
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Button } from '@atd/ui/components/button';
import { Spinner } from '@atd/ui/components/spinner';
import { RichText } from './markdown';
import { MessageImages } from './chat-image';
import { BotAvatar } from './bot-avatar';
import { argsOf } from './activity-state';

const kinds = {
  update_plan: ['更新清单', ListChecks],
  spawn_agent: ['子代理', Bot],
  delegate: ['子代理', Bot],
  list_directory: ['列出目录', FolderOpen],
  read_file: ['读取文件', FileText],
  find_files: ['查找文件', Search],
  search_text: ['搜索文件内容', Search],
  write_file: ['写入文件', FileText],
  edit_file: ['编辑文件', FileText],
  office_file: ['处理文档', FileText],
  read_tool_page: ['读取更多结果', FileText],
  web_search: ['联网搜索', Globe],
  attach_image: ['附加图片', FileText],
  browser: ['浏览器', Globe],
  bash: ['Bash', Terminal],
  powershell: ['PowerShell', Terminal],
  remember: ['记录偏好', Brain],
  mcp_call: ['调用 MCP', Terminal],
  mcp_tools: ['查询 MCP 工具', Search],
  summary: ['思考', Brain],
  batch_read: ['批量读取', ListChecks],
  atd_settings: ['管理 Atd 设置', ListChecks],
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

const Step = memo(function Step({ step, bots }) {
  const [expanded, setExpanded] = useState(false);
  const [label, Icon] = kinds[step.name] || [step.name, Terminal];
  const args = argsOf(step);
  const child = ['spawn_agent', 'delegate'].includes(step.name);
  const summary = step.name === 'summary';
  const method = summary && step.output?.startsWith('【方法摘要】');
  const batch = step.name === 'batch_read';
  const errors = batch ? step.steps?.filter((item) => item.state === 'error').length : 0;
  const state =
    step.state === 'done' && errors
      ? errors === step.steps.length
        ? 'error'
        : 'partial'
      : step.state;
  const output = method ? step.output.slice('【方法摘要】'.length) : step.output;
  const live = summary && step.state === 'working';
  const title = batch
    ? `共 ${args.calls?.length || 0} 项`
    : summary
      ? output
      : args.role || args.path || args.query || args.tool || args.title || args.action;
  const bot = child && bots?.find((b) => b.name === args.role);
  const detail = batch
    ? null
    : child
      ? args.task || args.question
      : args.command || args.script || step.input;
  return (
    <details
      onToggle={(e) => setExpanded(e.currentTarget.open)}
      className={
        child ? 'group/step my-2 min-w-0 rounded-xl border bg-muted/60 p-1' : 'group/step min-w-0'
      }
    >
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
          {typeof title === 'string' && title}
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
          ) : step.name === 'attach_image' && step.state === 'done' ? (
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

export const Activity = memo(function Activity({ steps, bots }) {
  return (
    <div className="grid min-w-0 grid-cols-1 gap-1" aria-label="执行过程">
      {steps.map((step, i) => (
        <Step key={step.id || i} step={step} bots={bots} />
      ))}
    </div>
  );
});

function failed(step) {
  return step.state === 'error' || step.state === 'partial' || step.steps?.some(failed);
}

export function TurnActivity({ steps, bots, status }) {
  const [open, setOpen] = useState(Boolean(status));
  const calls = steps.filter((step) => step.name !== 'summary');
  const errors = calls.filter(failed).length;
  const incomplete = calls.filter((step) => !failed(step) && step.state !== 'done').length;
  return (
    <details
      open={open}
      className="group/turn min-w-0"
      onToggle={(e) => setOpen(e.currentTarget.open)}
    >
      <summary className="flex cursor-pointer list-none items-center gap-2 rounded-lg px-2 py-1.5 text-xs text-muted-foreground hover:bg-muted focus-visible:ring-2 focus-visible:ring-ring">
        <ChevronRight className="size-3.5 group-open/turn:rotate-90" />
        {status || (calls.length ? '使用了 ' + calls.length + ' 次工具' : '思考过程')}
        {!!errors && <span className="text-destructive">· {errors} 次失败</span>}
        {!status && !!incomplete && <span>· {incomplete} 次未完成</span>}
        {!status && !!calls.length && !errors && !incomplete && ' · 全部完成'}
      </summary>
      {open && <Activity steps={steps} bots={bots} />}
    </details>
  );
}
