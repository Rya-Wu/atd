import { useLayoutEffect, useRef, useState } from 'react';
import {
  GripVertical,
  FileText,
  CornerUpLeft,
  Paperclip,
  FolderOpen,
  ArrowDown,
  ArrowUp,
  CornerDownLeft,
  Square,
  X,
} from 'lucide-react';
import { LauncherPreview } from './launcher-preview';
import { QuickResult } from './quick-result';
import { Reference } from './reference';
import { pasteReference } from './reference-text';
import { Badge } from '@atd/ui/components/badge';
import { Button } from '@atd/ui/components/button';
import { InputGroup, InputGroupTextarea, InputGroupAddon } from '@atd/ui/components/input-group';
import { BotAvatar } from './bot-avatar';
import { ChatImage } from './chat-image';
import { ComposerMenus } from './menus';
import { useSuggestions } from './use-suggestions';
import { ReplyHint, Recommendations } from './suggestions';
import { ScrollArea } from '@atd/ui/components/scroll-area';

// The native launcher wraps the content. Measure the footer, never the viewport
// it sizes. A hidden WebView may not deliver its first ResizeObserver callback.
function useLauncherSize({ launcher, post, quick, modal, question, popup, menuContent }) {
  const footer = useRef(null);
  useLayoutEffect(() => {
    if (!launcher) return;
    const panel = { 快捷处理: 238, 搜索对话: 352, 模型设置: 474, 快捷键: 554 }[modal] || 612;
    const element = footer.current;
    let reported = 0;
    function size() {
      const menuHeight =
        !modal && !question && popup && menuContent ? menuContent.offsetHeight + 8 : 0;
      const content = element.offsetHeight + menuHeight;
      const height = modal ? panel : question ? 330 : content;
      if (reported === height) return;
      reported = height;
      post('window', 'launcher', {
        height,
        request: quick,
        menuHeight,
        modelMenu: popup === 'model',
      });
    }
    size();
    const observer = new ResizeObserver(size);
    observer.observe(element);
    if (popup && menuContent) observer.observe(menuContent);
    return () => observer.disconnect();
  }, [launcher, post, quick, modal, question, popup, menuContent]);
  return footer;
}

export function Composer({
  away,
  bottom,
  info,
  modal,
  image,
  setImage,
  files,
  paste,
  input,
  notice,
  send,
  home,
  busy,
  pasting,
  approval,
  denied,
  quick,
  question,
  generating,
  hint,
  acceptHint,
  rejectHint,
  canSteer,
  onSteer,
  pendingNotes = [],
  quickAction,
  imageHint,
  result,
  dismissResult,
  ocrState,
  ...controls
}) {
  const { launcher, small, post, draft, blocked, popup, bot } = controls;
  const { task, material, quote, returnTo, resumeWork, revision, title, locked, failure } =
    controls;
  const [menuContent, setMenuContent] = useState(null);
  const [previewing, setPreviewing] = useState(false);
  const footer = useLauncherSize({
    launcher,
    post,
    quick,
    modal: image && previewing ? '图片预览' : modal,
    question,
    popup,
    menuContent,
  });
  const commands = useSuggestions({ ...controls, input, modal, question });
  const offer =
    hint &&
    !draft &&
    !blocked &&
    !material &&
    !image &&
    !files.length &&
    !modal &&
    !popup &&
    !question;
  const steering = canSteer && draft.trim() && !image && !material && !files.length;
  const submit = () => (steering ? onSteer(draft.trim()) : send());
  function keyDown(e) {
    if (e.nativeEvent.isComposing || e.keyCode === 229) return;
    if (commands.navigate(e)) return;
    if (
      commands.token &&
      e.key === 'Backspace' &&
      !e.repeat &&
      !e.altKey &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.shiftKey &&
      e.currentTarget.selectionStart === 0 &&
      e.currentTarget.selectionEnd === 0
    ) {
      e.preventDefault();
      commands.remove();
      return;
    }
    if (
      bot.id &&
      !blocked &&
      e.key === 'Backspace' &&
      !e.repeat &&
      !e.altKey &&
      !e.ctrlKey &&
      !e.metaKey &&
      !e.shiftKey &&
      e.currentTarget.selectionStart === 0 &&
      e.currentTarget.selectionEnd === 0
    ) {
      e.preventDefault();
      controls.resetBot();
      return;
    }
    if (offer && e.key === 'Escape') {
      e.preventDefault();
      rejectHint();
      return;
    }
    if (offer && e.key === 'Tab' && !e.shiftKey && !e.metaKey && !e.altKey && !e.ctrlKey) {
      e.preventDefault();
      acceptHint();
      return;
    }
    if (e.key === 'Enter' && !e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      if (ocrState === 'working') return;
      if (launcher && !draft.trim() && !material && !image && !files.length) {
        if (!blocked && !popup && !modal && !question) controls.workspace(false);
        return;
      }
      submit();
    }
  }
  const hasPreview = launcher && !!(image || material);
  const removeImage = () => {
    post('removeImage');
    setImage('');
    notice('');
  };
  const recommendations = (image || material) && (
    <Recommendations
      key={revision}
      {...{ image, imageHint, material, quickAction, ocrState, blocked }}
    />
  );
  const attachments = (
    <>
      {controls.restoreDocument && !launcher && (
        <Button variant="ghost" size="xs" className="mx-2 mt-1" onClick={controls.restoreDocument}>
          <FileText />
          继续编辑未保存的文档
        </Button>
      )}
      {(returnTo || bot.id || (launcher && task && (draft || material || image))) && (
        <InputGroupAddon align="block-start" className="flex min-w-0 gap-2 pt-1.5 text-xs">
          {returnTo && (
            <Button variant="secondary" size="xs" disabled={blocked} onClick={resumeWork}>
              <CornerUpLeft />
              返回原对话
            </Button>
          )}
          {bot.id && (
            <Badge
              variant="secondary"
              className="max-w-1/2 bg-ring/10 text-foreground"
              title={bot.name}
            >
              <BotAvatar bot={bot} className="size-4" />
              <span className="truncate">{bot.name}</span>
            </Badge>
          )}
          {(returnTo || task) && <span className="truncate">{returnTo ? '临时任务' : title}</span>}
        </InputGroupAddon>
      )}
      {!launcher && material && (
        <InputGroupAddon align="block-start" className="min-w-0 gap-1 pt-2">
          <Reference {...material} busy={busy} onRemove={() => quote(null)} />
        </InputGroupAddon>
      )}
      {!launcher && image && (
        <InputGroupAddon align="block-start">
          <div className="relative my-1 mr-1 inline-flex max-w-full">
            <ChatImage kind="draft" src={image} alt="待发送的图片" onPreview={setPreviewing} />
            <Button
              size="icon-xs"
              className="absolute -top-1.5 -right-1.5 rounded-full border bg-background text-foreground shadow-sm"
              aria-label="移除图片"
              title="移除图片"
              variant="outline"
              disabled={busy || ocrState === 'working'}
              onClick={removeImage}
            >
              <X />
            </Button>
          </div>
        </InputGroupAddon>
      )}
      {!launcher && recommendations}
      {files.length > 0 && (
        <InputGroupAddon align="block-start" className="min-w-0 flex-wrap gap-1">
          {files.map((path, index) => {
            const folder = controls.folder && index === files.length - 1;
            const name = path.split(/[\\/]/).at(-1) || path;
            return (
              <div
                className="flex max-w-full min-w-0 items-center rounded-lg bg-muted"
                key={path + index}
              >
                {folder ? (
                  <span className="flex min-w-0 items-center gap-1 px-2 text-xs">
                    <FolderOpen />
                    <span className="truncate">{name}</span>
                  </span>
                ) : (
                  <Button
                    variant="ghost"
                    size="xs"
                    title={path}
                    className="min-w-0"
                    onClick={() => controls.viewAttachment({ name, path, input: true })}
                  >
                    <Paperclip />
                    <span className="truncate">{name}</span>
                  </Button>
                )}
                <Button
                  variant="ghost"
                  size="icon-xs"
                  aria-label={'移除 ' + name}
                  disabled={blocked}
                  onClick={() => post('removeFile', '', { index, revision })}
                >
                  <X />
                </Button>
              </div>
            );
          })}
        </InputGroupAddon>
      )}
    </>
  );
  const prompt = bot.id ? '问 ' + bot.name : home ? '问 Atd' : '继续对话';
  const field = (
    <div
      className={launcher && !hasPreview ? 'relative min-w-0 flex-1' : 'relative w-full min-w-0'}
    >
      {!launcher && commands.panel}
      {offer && <ReplyHint hint={hint} launcher={launcher} />}
      <div className="flex min-w-0 items-start">
        {commands.token && (
          <Button
            variant="secondary"
            size="xs"
            className="mt-1.5 ml-1 max-w-1/2 shrink-0 bg-ring/10 text-ring"
            title={'移除 ' + commands.token.title}
            aria-label={'移除 ' + commands.token.title}
            onClick={() => commands.remove()}
          >
            <commands.token.Icon />
            <span className="truncate">{commands.token.title}</span>
            <X />
          </Button>
        )}
        <InputGroupTextarea
          onPaste={(event) => {
            if (
              !canSteer &&
              !blocked &&
              !locked &&
              !controls.opening &&
              pasteReference(event, material, quote)
            )
              return;
            paste(event);
          }}
          onDragOver={(event) => {
            if (
              Array.from(event.dataTransfer.items).some(
                (item) => item.kind === 'file' && item.type.startsWith('image/'),
              )
            ) {
              event.preventDefault();
              event.dataTransfer.dropEffect = 'copy';
            }
          }}
          onDrop={paste}
          aria-label="消息"
          aria-describedby={offer ? 'atd-reply-hint' : undefined}
          readOnly={controls.opening}
          rows={1}
          className={
            launcher
              ? 'text-reading max-h-36 min-h-10 min-w-0 px-2 py-2'
              : '@2xl:text-reading max-h-20 min-h-10 px-3 pt-3 text-sm leading-6 sm:max-h-36'
          }
          ref={input}
          value={commands.value}
          onChange={(e) => commands.change(e.target.value)}
          aria-autocomplete="list"
          onBlur={commands.close}
          onFocus={commands.reopen}
          onKeyDown={keyDown}
          placeholder={
            offer
              ? ''
              : canSteer
                ? '给当前任务补充要求'
                : pasting
                  ? '正在处理图片…'
                  : generating && launcher
                    ? '正在回复…'
                    : hasPreview
                      ? '输入指令，或选择上方操作…'
                      : material
                        ? '输入要求'
                        : image
                          ? '输入问题'
                          : prompt
          }
        />
      </div>
    </div>
  );
  const feedback =
    info ||
    denied ||
    (controls.detached && '上一轮仍在运行，可先编辑，结束后发送。') ||
    (generating && !canSteer && draft.trim() && '正在回复，草稿已保留');
  const actions = (
    <>
      <ComposerMenus {...controls} hasPreview={hasPreview} setMenuContent={setMenuContent} />
      {canSteer && (
        <Button
          size="icon-sm"
          variant="ghost"
          aria-label="补充要求"
          title="补充要求 (Enter)"
          disabled={!steering}
          onClick={submit}
        >
          <CornerDownLeft />
        </Button>
      )}
      <Button
        className="rounded-full"
        size={small && !launcher ? 'icon-sm' : 'icon'}
        aria-label={controls.detached ? '发送' : busy ? '停止' : '发送'}
        title={controls.detached ? '请等待上一轮结束' : busy ? '停止' : '发送 (Enter)'}
        disabled={
          controls.detached ||
          pasting ||
          ocrState === 'working' ||
          (!busy && ((!draft.trim() && !image && !material) || !!approval || !!denied))
        }
        onClick={() => (busy ? post('stop') : submit())}
      >
        {busy && !controls.detached ? <Square /> : <ArrowUp />}
      </Button>
    </>
  );
  return (
    <footer
      ref={footer}
      data-floating={launcher && popup && !modal && !question ? '' : undefined}
      data-launcher={launcher || undefined}
      className={
        launcher
          ? 'relative w-full shrink-0 py-1.5 pr-3 pl-5 text-muted-foreground'
          : '@container relative mx-auto w-full max-w-3xl shrink-0 px-3 pt-1 pb-3 lg:px-6 lg:pb-5'
      }
    >
      {launcher && (
        <div
          data-drag-handle=""
          title="拖动窗口"
          className="absolute inset-y-0 left-0 flex w-5 cursor-grab touch-none items-center justify-center text-muted-foreground/60 select-none hover:text-foreground active:cursor-grabbing"
        >
          <GripVertical className="size-4" />
        </div>
      )}
      {!launcher && !popup && !modal && away && (
        <Button
          aria-label="回到底部"
          title="回到底部"
          className="absolute -top-10 left-1/2 z-10 -translate-x-1/2 rounded-full bg-background shadow-sm hover:bg-muted"
          variant="outline"
          size={small ? 'icon-sm' : 'icon'}
          onClick={bottom}
        >
          <ArrowDown />
        </Button>
      )}
      {!modal && feedback && (
        <ScrollArea className="max-h-16 rounded-xl bg-background" gutter="none">
          <p
            role={denied || feedback === failure ? 'alert' : 'status'}
            className={
              'px-2 py-1 text-xs leading-5 wrap-anywhere ' +
              (denied || feedback === failure ? 'text-destructive' : 'text-muted-foreground')
            }
          >
            {feedback}
            {locked && (
              <Button size="xs" variant="link" disabled={blocked} onClick={() => controls.go(-1)}>
                新建对话
              </Button>
            )}
          </p>
        </ScrollArea>
      )}
      {!!pendingNotes.length && !launcher && (
        <output className="block truncate px-3 pb-1 text-xs text-muted-foreground">
          待处理的补充要求 · {pendingNotes.at(-1)}
        </output>
      )}
      {result ? (
        <QuickResult
          result={result}
          dismiss={dismissResult}
          launcher={launcher}
          stop={() => post('stop')}
        />
      ) : launcher ? (
        <>
          <ScrollArea className="max-h-64" gutter="none">
            {attachments}
          </ScrollArea>
          {hasPreview && (
            <>
              <LauncherPreview
                key={revision}
                {...{ material, image, removeImage }}
                busy={busy && !controls.detached && !controls.loadingWorkspace}
                pasting={pasting}
                removeText={() => quote(null)}
                onPreview={setPreviewing}
              />
              {recommendations}
            </>
          )}
          {commands.panel}
          <InputGroup className="h-auto gap-1 rounded-none border-0 bg-transparent py-1 text-foreground">
            {field}
            {hasPreview ? (
              <InputGroupAddon align="block-end" className="min-w-0 gap-1 px-1 pb-1">
                {actions}
              </InputGroupAddon>
            ) : (
              actions
            )}
          </InputGroup>
        </>
      ) : (
        <InputGroup className="border-border bg-background shadow-sm">
          <ScrollArea className="max-h-40 w-full sm:max-h-52" gutter="none">
            {attachments}
          </ScrollArea>
          {field}
          <InputGroupAddon align="block-end" className="min-w-0 gap-0.5 px-2 pb-2">
            {actions}
          </InputGroupAddon>
        </InputGroup>
      )}
    </footer>
  );
}
