import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Button } from '@atd/ui/components/button';
import { Textarea } from '@atd/ui/components/textarea';
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@atd/ui/components/tooltip';
import {
  Eye,
  PenLine,
  FileText,
  Maximize2,
  Minimize2,
  X,
  Undo2,
  Redo2,
  FolderOpen,
  Save,
  Sparkles,
} from 'lucide-react';
import { Spinner } from '@atd/ui/components/spinner';
import { DocumentText } from './markdown';
import { hasUnsavedDocument, useDocumentEditor } from './document-state';
import { Review } from './document-review';
import { DocumentActions } from './document-actions';
import { useDocumentActions } from './use-document-actions';

export function DocumentPane({
  page,
  setPage,
  wide,
  enlarge,
  preview,
  post,
  change,
  propose,
  busy,
  locked,
  canSplit,
  feedback,
  visible,
  children,
  onNew,
  comment,
}) {
  const editor = useDocumentEditor(page, setPage, change, propose);
  const { patch, review, stale, accept, canUndo, canRedo, travel } = editor;
  const tools = useDocumentActions(page, editor, comment);
  const { body, reading, annotation } = page;
  const generating = feedback?.generating && !review;
  const canEdit = !busy && !locked && !review;
  const resume = annotation?.note && !tools.popup;
  function save() {
    if (!busy && !review) post('save', body);
  }
  function open() {
    post('document', '', { dirty: hasUnsavedDocument(page, change) });
  }
  function close() {
    enlarge(false);
    preview(false);
  }
  const action = (Icon, label, onClick, disabled = false) => (
    <Tooltip>
      <TooltipTrigger asChild>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={label}
          disabled={disabled}
          onClick={onClick}
        >
          <Icon />
        </Button>
      </TooltipTrigger>
      <TooltipContent>{label}</TooltipContent>
    </Tooltip>
  );

  return (
    <section
      data-document=""
      aria-label="文档"
      className="@container flex h-full min-w-0 flex-col bg-background"
    >
      <TooltipProvider delayDuration={400}>
        <header className="flex shrink-0 flex-wrap items-center gap-1 border-b bg-sidebar px-3 py-2 text-sm text-muted-foreground">
          <h1 className="mr-auto flex min-w-0 flex-1 items-center gap-2 font-medium text-foreground">
            <FileText className="size-4 shrink-0 text-muted-foreground" />
            <span className="truncate" title={page.name}>
              {page.name}
            </span>
            {body !== page.saved && (
              <span className="shrink-0 text-xs font-normal text-status-amber">未保存</span>
            )}
          </h1>
          {action(FolderOpen, '打开文档', open, busy)}
          {action(Save, '另存为', save, busy || !!review)}
          {!review && (
            <div className="order-last flex w-full items-center gap-1 @lg:order-none @lg:w-auto">
              {action(Undo2, '撤销修改', () => travel(true), !canUndo)}
              {action(Redo2, '重做', () => travel(false), !canRedo)}
              <Button
                size="sm"
                variant={resume ? 'secondary' : 'ghost'}
                className="ml-auto text-foreground"
                title="AI 编辑 · Ctrl + K"
                aria-keyshortcuts="Control+k"
                onClick={tools.begin}
                disabled={!canEdit}
              >
                <Sparkles className={resume ? 'text-ring' : undefined} />
                {resume ? '继续修改' : 'AI 编辑'}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                disabled={!body && !reading}
                onClick={() => patch({ reading: !reading, typing: null })}
              >
                {reading ? <PenLine /> : <Eye />}
                {reading ? '原文' : '预览'}
              </Button>
            </div>
          )}
          {canSplit &&
            action(wide ? Minimize2 : Maximize2, wide ? '还原文档宽度' : '展开文档', () =>
              enlarge(!wide),
            )}
          {action(X, '收起文档', close)}
        </header>
      </TooltipProvider>
      {locked && (
        <div className="flex items-center justify-between gap-2 bg-muted px-3 py-1 text-xs">
          当前对话只读
          <Button variant="outline" size="xs" disabled={busy} onClick={onNew}>
            新对话
          </Button>
        </div>
      )}
      {feedback && (generating || feedback.text || children) && (
        <div className="grid max-h-1/3 min-h-0 gap-2 overflow-auto border-b bg-sidebar px-3 py-2">
          {generating && (
            <output className="flex items-center gap-2 text-xs">
              <Spinner />
              {feedback.edit ? '正在改写选区…' : '正在生成回复…'}
              <Button className="ml-auto" size="xs" variant="outline" onClick={feedback.stop}>
                停止
              </Button>
            </output>
          )}
          {feedback.text && (
            <p
              role={feedback.error ? 'alert' : 'status'}
              className={
                feedback.error
                  ? 'text-xs wrap-anywhere text-destructive'
                  : 'text-xs wrap-anywhere text-muted-foreground'
              }
            >
              {feedback.text}
            </p>
          )}
          {children}
        </div>
      )}
      <article
        key={page.id}
        className="text-reading mx-auto flex min-h-0 w-full max-w-2xl flex-1 flex-col gap-3 p-3 @md:p-5 @2xl:text-base @2xl:leading-7"
      >
        {review ? (
          <Review
            review={review}
            stale={stale}
            accept={accept}
            dismiss={editor.discard}
            revise={(event) => {
              propose(null);
              tools.revise(event);
            }}
            stop={() => post('stop')}
          />
        ) : reading ? (
          <ScrollArea
            className="flex-1 p-1"
            viewportRef={editor.previewProps.viewportRef}
            viewportProps={tools.preview}
          >
            <DocumentText text={body} mark={visible && canEdit ? tools.mark : null} />
          </ScrollArea>
        ) : (
          <Textarea
            {...editor.input}
            {...tools.field}
            autoSize={false}
            aria-label="文档正文"
            className="text-reading field-sizing-fixed min-h-0 flex-1 resize-none overflow-auto border-transparent bg-transparent p-2 caret-ring shadow-none focus-visible:border-ring/50 focus-visible:ring-2 focus-visible:ring-ring/10 @2xl:text-base @2xl:leading-7"
            placeholder="开始写作…"
          />
        )}
        {canEdit && visible && tools.popup && <DocumentActions {...tools.popup} />}
      </article>
    </section>
  );
}
