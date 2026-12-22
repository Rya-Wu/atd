import { MemberList } from './member-list';
import { MemberPanel } from './member-panel';
import { memberTurns } from './member-model';
import { LinkedText } from './preview-links';
import { inputFile } from './preview-files';
import { Reference } from './reference';
import { wholeText } from './reference-text';
import { BotAvatar } from './bot-avatar';
import { TurnActivity, DocumentCard } from './activity';
import { turnActivities, fencedDocument, turnAttachments } from './activity-state';
import { Swarm, RunButton } from './swarm';
import { copyText as copyAndMark } from './bridge';
import {
  ContextMenu,
  ContextMenuTrigger,
  ContextMenuContent,
  ContextMenuItem,
} from '@atd/ui/components/context-menu';
import { Fragment, memo, useState, useRef } from 'react';
import { Button } from './hint-button';
import { Item, ItemContent, ItemTitle, ItemActions } from '@atd/ui/components/item';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Empty, EmptyHeader, EmptyTitle } from '@atd/ui/components/empty';
import { Spinner } from '@atd/ui/components/spinner';
import { Brain, Check, Copy } from 'lucide-react';
import { MessageImages } from './chat-image';
import { ChatAnswer } from './answers/answer';
import logo from '../brand/128.png';

const dateTime = new Intl.DateTimeFormat('zh-CN', {
  dateStyle: 'medium',
  timeStyle: 'medium',
  hour12: false,
});
const Turn = memo(function Turn({
  message: m,
  notice,
  index,
  viewAttachment,
  continuation,
  checking,
}) {
  const at = m.finishedAt ?? m.at;
  const timestamp = at ? dateTime.format(at * 1000) : undefined;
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
      <div data-turn={index} className="group/turn flex min-w-0 flex-col items-end gap-2">
        <MessageImages pictures={m.pictures} user />
        {reference && (
          <div className="w-full max-w-sm">
            <Reference text={reference} source={m.source} />
          </div>
        )}
        {m.refs?.length > 0 && (
          <div className="flex max-w-full flex-wrap justify-end gap-1">
            {m.refs.map((ref, index) => (
              <Button
                key={index}
                size="xs"
                variant="outline"
                className="max-w-full font-normal"
                onClick={() => viewAttachment(inputFile(m, index))}
              >
                <span className="truncate">{ref}</span>
              </Button>
            ))}
          </div>
        )}
        <div className="flex w-full min-w-0 items-center justify-end gap-1">
          <Button
            variant="ghost"
            size="icon-xs"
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
              <span className="text-reading min-w-0 wrap-anywhere whitespace-pre-wrap @2xl:text-base @2xl:leading-7">
                <LinkedText>{question}</LinkedText>
              </span>
            </Item>
          )}
        </div>
      </div>
    );
  }
  const text = m.pictures?.length && m.text === '图片已生成' ? '' : m.text;
  const document = !m.plain && !m.streaming && !m.incomplete && fencedDocument(text);
  return (
    <article
      data-turn={index}
      data-continuation={continuation || undefined}
      className="group/turn grid min-w-0 grid-cols-1 gap-1.5 data-continuation:-mt-1.5 @2xl:gap-2 @2xl:data-continuation:-mt-2.5"
    >
      {!continuation && (
        <div className="text-compact flex min-h-6 min-w-0 items-center gap-2 font-medium @2xl:text-sm">
          <img alt="" src={logo} className="size-5 shrink-0" />
          <span>Piu</span>
          {m.streaming && !checking && (
            <Spinner className="size-3.5 shrink-0 text-muted-foreground" />
          )}
        </div>
      )}
      {document ? (
        <DocumentCard document={document} openDocument={viewAttachment} />
      ) : m.plain ? (
        <p className="wrap-anywhere whitespace-pre-wrap">
          <LinkedText>{text}</LinkedText>
        </p>
      ) : (
        text && <ChatAnswer text={text} streaming={m.streaming} />
      )}
      {m.stopped && <span className="text-xs text-muted-foreground">用户手动停止</span>}
      {!m.streaming && text && (
        <div className="flex items-center gap-1 text-muted-foreground opacity-0 group-hover/turn:opacity-100 focus-within:opacity-100">
          <Button variant="ghost" size="icon-xs" aria-label="复制消息" onClick={copyText}>
            {copied ? <Check /> : <Copy />}
          </Button>
          {timestamp && <time className="text-xs">{timestamp.slice(-8)}</time>}
        </div>
      )}
    </article>
  );
});

export function Transcript({
  pendingNotes = [],
  runningBot,
  onMainSteer,
  onMainSend,
  task,
  home,
  lines,
  busy,
  approval,
  request,
  onRead,
  viewportRef,
  post,
  bot,
  bots,
  viewAttachment,
  notice,
  operation,
  earlier,
  progress,
  resumeRun,
}) {
  const { groups, continuations } = turnActivities(
    lines,
    !!approval || ['send', 'decide', 'resumeRun'].includes(operation),
  );
  const tail = lines.at(-1);
  const liveNote = progress?.replyNote || (tail?.streaming && tail.thought);
  const attachments = turnAttachments(lines, ['send', 'decide', 'resumeRun'].includes(operation));
  const latestGraph = lines.findLast((m) => m.graph)?.graph;
  const activeGraph =
    latestGraph &&
    !['done', 'stopped', 'error'].includes(latestGraph.phase) &&
    (!progress?.run || !latestGraph.run || latestGraph.run === progress.run)
      ? latestGraph
      : null;
  const pending =
    activeGraph?.phase === 'waiting'
      ? activeGraph.workers.find((w) => w.state === 'approval')
      : null;
  const turns = memberTurns(
    lines,
    bots,
    runningBot,
    progress,
    !!approval || ['send', 'decide', 'resumeRun'].includes(operation),
  );
  const [selected, choose] = useState(null);
  const [menu, show] = useState(null);
  const [drafts, setDrafts] = useState({});
  const index =
    selected?.task === task
      ? Array.from(turns.keys()).find((i) => turns.get(i).some((m) => m.idKey === selected.id))
      : null;
  const member = turns.get(index)?.find((m) => m.idKey === selected.id);
  const draftKey = member && task + ':' + member.idKey;
  function select(id) {
    show(null);
    choose(id ? { task, id } : null);
  }
  function overview(i) {
    const members = turns.get(i);
    return (
      members && (
        <MemberList
          {...{ members, bots }}
          open={menu?.task === task && menu?.index === i}
          show={(v) => show(v ? { task, index: i } : null)}
          onSelect={select}
        />
      )
    );
  }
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
    const paragraph = event.target.closest('[data-narration]');
    const process = paragraph?.closest('[data-process]');
    const narration =
      process && groups.get(Number(process.dataset.process))?.steps[paragraph.dataset.narration];
    chosen.current = text || narration?.output || wholeText(lines[index]);
    setWhole(!text);
    if (!chosen.current) event.preventDefault();
  }
  if (home)
    return (
      <Empty className="min-h-0 flex-1 gap-3 overflow-hidden p-2">
        <EmptyHeader className="max-w-full gap-3">
          {bot.id ? (
            <BotAvatar bot={bot} className="size-8" />
          ) : (
            <img alt="" src={logo} className="size-12 shrink-0" />
          )}
          <EmptyTitle
            className="truncate text-xl font-semibold tracking-tight @lg:text-2xl"
            title={bot.id ? bot.name : undefined}
          >
            {bot.id ? bot.name : '有什么可以帮你？'}
          </EmptyTitle>
        </EmptyHeader>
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
            aria-busy={operation === 'open'}
            className="text-reading mx-auto flex max-w-3xl min-w-0 flex-col gap-4 px-4 py-2 @2xl:gap-5 @2xl:px-6 @2xl:py-5 @2xl:text-base @2xl:leading-7"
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
                {!message.graph && !message.steps && message.role !== 'user' && overview(i)}
                {message.graph ? (
                  <Swarm
                    key={message.graph.id || i}
                    bots={bots}
                    graph={message.graph}
                    {...{
                      overview: overview(i),
                      selectMember: (id) => {
                        const target = turns
                          .get(i)
                          ?.find((m) => m.graph === message.graph && m.id === id);
                        if (!target) return false;
                        select(target.idKey);
                        return true;
                      },
                      busy,
                      progress: message.graph === activeGraph ? progress : null,
                      post,
                      resumeRun,
                    }}
                  />
                ) : message.steps ? (
                  groups.get(i) && (
                    <TurnActivity
                      key={task + ':' + i}
                      index={i}
                      overview={overview(i)}
                      {...groups.get(i)}
                      bots={bots}
                    />
                  )
                ) : (
                  <Turn
                    viewAttachment={viewAttachment}
                    index={i}
                    key={task + ':' + i}
                    message={message}
                    checking={message.streaming && liveNote}
                    continuation={continuations.has(i)}
                    notice={notice}
                  />
                )}
                {message.role === 'user' && overview(i)}
                {attachments.get(i)?.pictures.length > 0 && (
                  <MessageImages pictures={attachments.get(i).pictures} />
                )}
                {attachments.get(i)?.docs.map((doc, j) => (
                  <DocumentCard key={j} document={doc} openDocument={viewAttachment} />
                ))}
              </Fragment>
            ))}
            {busy && liveNote && (
              <output className="reply-action text-compact -mt-1.5 flex min-w-0 items-center gap-1.5 text-muted-foreground @2xl:-mt-2.5 @2xl:text-sm">
                <Brain className="size-4 shrink-0" aria-hidden="true" />
                <span className="truncate">{liveNote}</span>
              </output>
            )}
            {pendingNotes.length > 0 && (
              <div className="grid justify-items-end gap-1">
                {pendingNotes.map((text, i) => (
                  <Item key={i} variant="muted" size="xs" className="w-fit max-w-5/6 px-3">
                    <span className="min-w-0 wrap-anywhere whitespace-pre-wrap">{text}</span>
                  </Item>
                ))}
                <output className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <Spinner className="size-3.5" />
                  正在引导模型
                </output>
              </div>
            )}
            {!activeGraph && (
              <div className="self-start empty:hidden">
                <RunButton {...{ busy, progress, post, resumeRun }} />
              </div>
            )}
            {busy &&
              !activeGraph &&
              !liveNote &&
              ['sending', 'send'].includes(operation) &&
              lines.at(-1)?.role === 'user' && (
                <div className="flex min-h-7 items-center gap-2 text-sm font-medium">
                  <img src={logo} alt="" className="size-5 shrink-0" />
                  Piu
                  <Spinner className="size-3.5 text-muted-foreground" />
                </div>
              )}
            {busy && ['compact', 'earlier'].includes(operation) && (
              <output className="flex items-center gap-2 text-xs text-muted-foreground">
                <Spinner />
                {operation === 'compact' ? '正在生成对话摘要…' : '正在加载更早消息…'}
              </output>
            )}
            <Approval
              {...{
                approval,
                busy,
                request,
                pending,
                swarm: activeGraph && !activeGraph.flow,
              }}
            />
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
        </ContextMenuContent>
      </ContextMenu>
      {member && (
        <MemberPanel
          key={draftKey}
          {...{ member, bots, task, progress, post, busy, approval, onMainSteer, onMainSend }}
          note={drafts[draftKey]}
          setNote={(value) => setDrafts((old) => ({ ...old, [draftKey]: value }))}
          close={() => select(null)}
          back={() => {
            choose(null);
            show({ task, index });
          }}
        />
      )}
    </ScrollArea>
  );
}

export function Approval({ approval, busy, request, pending, swarm }) {
  const retry = pending?.retry || (swarm && pending?.detail);
  if (!approval) return null;
  return (
    <Item variant="outline" className="flex-col items-stretch">
      <ItemContent>
        <ItemTitle>{retry ? '节点执行失败 · 等待重试' : '需要审批'}</ItemTitle>
        <p className="text-sm wrap-anywhere whitespace-pre-wrap">{approval}</p>
        <p className="text-xs text-muted-foreground">发送新消息将跳过本次审批。</p>
      </ItemContent>
      <ItemActions className="justify-end">
        <Button variant="outline" disabled={busy} onClick={() => request('decide')}>
          {swarm && pending ? '跳过' : pending?.kind === 'bot' ? '拒绝并停止' : '拒绝'}
        </Button>
        <Button disabled={busy} onClick={() => request('decide', '', { allow: true })}>
          {retry ? '重试此节点' : '允许一次'}
        </Button>
      </ItemActions>
    </Item>
  );
}
