import { Reference } from './reference';
import { wholeText } from './reference-text';
import { BotAvatar } from './bot-avatar';
import { Activity, TurnActivity, DocumentCard } from './activity';
import { turnActivities, fencedDocument, turnAttachments } from './activity-state';
import { Swarm, RunButton } from './swarm';
import { copyText as copyAndMark } from './bridge';
import {
  ContextMenu,
  ContextMenuTrigger,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
} from '@atd/ui/components/context-menu';
import { Languages, BookOpenText, ListChecks } from 'lucide-react';
import { Fragment, memo, useState, useRef } from 'react';
import { Badge } from '@atd/ui/components/badge';
import { Button } from '@atd/ui/components/button';
import { Item, ItemContent, ItemTitle, ItemActions } from '@atd/ui/components/item';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Empty, EmptyHeader, EmptyTitle, EmptyContent } from '@atd/ui/components/empty';
import { Spinner } from '@atd/ui/components/spinner';
import { Check, Copy, FilePenLine, PanelLeftOpen } from 'lucide-react';
import { MessageImages } from './chat-image';
import { RichText } from './markdown';
import logo from '../assets/icon-128.png';

const dateTime = new Intl.DateTimeFormat('zh-CN', {
  dateStyle: 'medium',
  timeStyle: 'medium',
  hour12: false,
});
const Turn = memo(function Turn({ message: m, notice, index, viewAttachment }) {
  const timestamp = m.at ? dateTime.format(m.at * 1000) : undefined;
  const [copied, copy] = useState(false);
  async function copyText() {
    try {
      await copyAndMark(wholeText(m));
      copy(true);
      setTimeout(() => copy(false), 1400);
    } catch {
      notice('请选中文字后按 Ctrl+C');
    }
  }
  if (m.role === 'tool')
    return (
      <details
        data-turn={index}
        className="min-w-0 rounded-lg border px-3 py-2 text-xs text-muted-foreground"
      >
        <summary className="cursor-pointer font-medium">工具结果</summary>
        <pre className="mt-2 max-h-48 overflow-auto wrap-anywhere whitespace-pre-wrap">
          {m.text}
        </pre>
      </details>
    );
  if (m.role === 'user') {
    const reference = m.material || (m.text.length > 1024 ? m.text : '');
    const question = m.material || !reference ? m.text : '';
    return (
      <div
        title={timestamp}
        data-turn={index}
        className="group/turn flex min-w-0 flex-col items-end gap-2"
      >
        <MessageImages pictures={m.pictures} user />
        {reference && (
          <div className="w-full max-w-sm">
            <Reference text={reference} source={m.source} />
          </div>
        )}
        {m.refs?.length > 0 && (
          <div className="flex max-w-full flex-wrap justify-end gap-1">
            {m.refs.map((ref, index) => (
              <Badge key={index} variant="outline" className="max-w-full font-normal">
                <span className="truncate" title={ref}>
                  {ref}
                </span>
              </Badge>
            ))}
          </div>
        )}
        <div className="flex w-full min-w-0 items-center justify-end gap-1">
          {timestamp && (
            <time className="hidden shrink-0 text-xs text-muted-foreground opacity-0 group-hover/turn:opacity-100 @2xl:block">
              {timestamp.slice(-8)}
            </time>
          )}
          <Button
            variant="ghost"
            size="icon-xs"
            title={copied ? '已复制' : '复制提问'}
            aria-label="复制提问"
            onClick={copyText}
            className="shrink-0 text-muted-foreground opacity-0 group-hover/turn:opacity-100 focus-visible:opacity-100"
          >
            {copied ? <Check /> : <Copy />}
          </Button>
          {question && (
            <Item
              variant="muted"
              size="xs"
              className="w-fit max-w-11/12 px-3 @2xl:max-w-5/6 @2xl:px-4"
            >
              <span className="text-compact min-w-0 wrap-anywhere whitespace-pre-wrap @2xl:text-sm @2xl:leading-6">
                {question}
              </span>
            </Item>
          )}
        </div>
      </div>
    );
  }
  const text = m.pictures?.length && m.text === '图片已生成' ? '' : m.text;
  const document = !m.plain && !m.streaming && fencedDocument(text);
  return (
    <article
      title={timestamp}
      data-turn={index}
      className="group/turn grid min-w-0 grid-cols-1 gap-1.5 @2xl:gap-2"
    >
      <div className="text-compact flex min-h-6 min-w-0 items-center gap-2 font-medium @2xl:text-sm">
        <img alt="" src={logo} className="size-5 shrink-0" />
        <span>Atd</span>
        {timestamp && (
          <time className="shrink-0 text-xs font-normal text-muted-foreground opacity-0 group-hover/turn:opacity-100">
            {timestamp.slice(-8)}
          </time>
        )}
        {m.streaming && <Spinner className="size-3.5 shrink-0 text-muted-foreground" />}
        {!m.streaming && text && (
          <div className="ml-auto flex items-center gap-0.5 text-muted-foreground">
            {!document && (
              <Button
                variant="ghost"
                size="icon-xs"
                aria-label="在文档中编辑"
                title="在文档中编辑"
                onClick={() => viewAttachment({ name: '回复.md', body: text })}
              >
                <FilePenLine />
              </Button>
            )}
            <Button
              variant="ghost"

              size="icon-xs"
              aria-label="复制消息"
              title={copied ? '已复制' : '复制消息'}
              onClick={copyText}
            >
              {copied ? <Check /> : <Copy />}
            </Button>
          </div>
        )}
      </div>
      {document ? (
        <DocumentCard document={document} openDocument={viewAttachment} />
      ) : m.plain ? (
        <p className="wrap-anywhere whitespace-pre-wrap">{text}</p>
      ) : (
        text && <RichText text={text} streaming={m.streaming} />
      )}
      {m.stopped && <small className="text-muted-foreground">已停止生成</small>}
    </article>
  );
});

export function Transcript({
  home,
  lines,
  busy,
  approval,
  request,
  onRead,
  viewportRef,
  post,
  workspace,
  large,
  bot,
  bots,
  viewAttachment,
  notice,
  operation,
  earlier,
  locked,
  recovery,
  restoreFailed,
  progress,
  resumeRun,
  applySelection,
}) {
  const groups = turnActivities(
    lines,
    !recovery && (!!approval || ['send', 'decide', 'resumeRun'].includes(operation)),
  );
  const attachments = turnAttachments(
    lines,
    ['send', 'decide', 'resumeRun'].includes(operation) && !recovery,
  );
  const activeGraph = lines.findLast(
    (m) => m.graph && !['done', 'stopped'].includes(m.graph.phase),
  )?.graph;
  const inGraph = !!approval && activeGraph?.phase === 'waiting';
  const chosen = useRef('');
  const [whole, setWhole] = useState(false);
  function capture(event) {
    const selected = window.getSelection();
    const local =
      selected?.rangeCount &&
      !selected.isCollapsed &&
      event.currentTarget.contains(selected.getRangeAt(0).commonAncestorContainer);
    const text = local ? selected.toString().trim() : '';
    const index = event.target.closest('[data-turn]')?.dataset.turn;
    chosen.current = text || wholeText(lines[index]);
    setWhole(!text);
    if (!chosen.current) event.preventDefault();
  }
  if (home)
    return (
      <Empty className="min-h-0 flex-1 gap-3 overflow-hidden p-2">
        <EmptyHeader className="max-w-full flex-row">
          {bot.id ? (
            <BotAvatar bot={bot} className="size-8" />
          ) : (
            <img alt="" src={logo} className="size-8 shrink-0" />
          )}
          <EmptyTitle className="truncate text-lg font-semibold" title={bot.name}>
            {bot.id ? bot.name : 'Atd'}
          </EmptyTitle>
        </EmptyHeader>
        {!large && (
          <EmptyContent className="text-muted-foreground">
            <Button variant="ghost" size="sm" onClick={() => workspace(true)}>
              <PanelLeftOpen />
              工作台
            </Button>
          </EmptyContent>
        )}
      </Empty>
    );
  return (
    <ScrollArea
      className="@container min-h-0 flex-1"
      viewportRef={viewportRef}
      gutter="none"
      viewportProps={{
        onScroll: onRead,
      }}
    >
      <ContextMenu>
        <ContextMenuTrigger asChild className="select-text" onContextMenu={capture}>
          <div
            data-reading=""
            className="text-compact mx-auto flex max-w-3xl min-w-0 flex-col gap-4 px-4 py-2 @2xl:gap-5 @2xl:px-6 @2xl:py-5 @2xl:text-sm @2xl:leading-6"
          >
            {earlier && (
              <Button
                size="sm"
                variant="ghost"
                disabled={busy || !!approval}
                className="self-center text-muted-foreground"
                onClick={() => request('earlier', earlier)}
              >
                加载更早消息
              </Button>
            )}
            {lines.map((message, i) => (
              <Fragment key={i}>
                {message.graph ? (
                  <Swarm
                    key={message.graph.id || i}
                    bots={bots}
                    graph={message.graph}
                    {...{
                      approval: inGraph && message.graph === activeGraph ? approval : '',
                      request,
                      busy,
                      locked,
                      progress,
                      post,
                      resumeRun,
                    }}
                  />
                ) : groups.has(i) ? (
                  groups.get(i) && (
                    <TurnActivity
                      key={groups.get(i).status ? 'active' : 'finished'}
                      {...groups.get(i)}
                      bots={bots}
                    />
                  )
                ) : message.steps ? (
                  <Activity key={i} steps={message.steps} bots={bots} />
                ) : (
                  <Turn
                    viewAttachment={viewAttachment}
                    index={i}
                    key={i}
                    message={message}
                    notice={notice}
                  />
                )}
                {attachments.get(i)?.pictures.length > 0 && (
                  <MessageImages pictures={attachments.get(i).pictures} />
                )}
                {attachments.get(i)?.docs.map((doc, j) => (
                  <DocumentCard key={j} document={doc} openDocument={viewAttachment} />
                ))}
              </Fragment>
            ))}
            {recovery && (
              <Item variant="outline" size="xs" className="gap-2">
                <ItemContent className="min-w-0">
                  <ItemTitle>未完成回复</ItemTitle>
                  <p role="alert" className="text-xs leading-5 wrap-anywhere text-destructive">
                    {recovery.reason}
                  </p>
                </ItemContent>
                <ItemActions>
                  <Button
                    variant="secondary"
                    size="sm"
                    disabled={busy || !!approval}
                    onClick={restoreFailed}
                  >
                    恢复草稿
                  </Button>
                </ItemActions>
              </Item>
            )}
            {!activeGraph && (
              <div className="self-start">
                <RunButton {...{ busy, progress, post, resumeRun, locked }} />
              </div>
            )}
            {busy &&
              !activeGraph &&
              !lines.at(-1)?.streaming &&
              !lines.at(-1)?.steps?.some((step) => step.state === 'working') && (
                <output className="flex items-center gap-2 text-xs text-muted-foreground">
                  <Spinner />
                  {operation === 'sending'
                    ? '正在发送…'
                    : operation === 'compact'
                      ? '正在生成对话摘要…'
                      : operation === 'open' || operation === 'earlier'
                        ? '正在打开对话…'
                        : '等待回复…'}
                </output>
              )}
            {!inGraph && <Approval {...{ approval, busy, locked, request }} />}
          </div>
        </ContextMenuTrigger>
        <ContextMenuContent className="w-44 bg-background">
          <ContextMenuItem
            onSelect={async () => {
              try {
                await copyAndMark(chosen.current);
              } catch {
                notice('请用 Ctrl+C 复制选区。');
              }
            }}
          >
            <Copy />
            {whole ? '复制整条消息' : '复制选区'}
          </ContextMenuItem>
          <ContextMenuSeparator />
          {[
            [Languages, '中英互译', 'translate'],
            [BookOpenText, '解释内容', 'explain'],
            [ListChecks, '整理要点', 'extract'],
          ].map(([Glyph, label, op]) => (
            <ContextMenuItem
              key={op}
              disabled={busy || !!approval}
              onSelect={() => applySelection(op, chosen.current)}
            >
              <Glyph />
              {label}
            </ContextMenuItem>
          ))}
        </ContextMenuContent>
      </ContextMenu>
    </ScrollArea>
  );
}

export function Approval({ approval, busy, locked, request }) {
  if (!approval) return null;
  return (
    <Item variant="outline" className="flex-col items-stretch">
      <ItemContent>
        <ItemTitle>需要审批</ItemTitle>
        <p className="text-sm wrap-anywhere whitespace-pre-wrap">{approval}</p>
      </ItemContent>
      <ItemActions className="justify-end">
        <Button variant="outline" disabled={busy} onClick={() => request('decide')}>
          拒绝
        </Button>
        <Button disabled={busy || locked} onClick={() => request('decide', '', { allow: true })}>
          允许一次
        </Button>
      </ItemActions>
    </Item>
  );
}
