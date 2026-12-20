import { useState } from 'react';
import { Button } from '@atd/ui/components/button';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Spinner } from '@atd/ui/components/spinner';
import { Check, Copy, X } from 'lucide-react';
import { RichText } from './markdown';
import { MessageImages } from './chat-image';
import { copyText } from './bridge';

import { actionLabel } from './quick-actions';

export function QuickResult({ result, dismiss, launcher, stop }) {
  const { action, text, error, pictures, pending } = result;
  const [copy, setCopy] = useState('');
  const local = action === 'format' || action === 'ocr';
  return (
    <section aria-label="快捷处理结果" className="min-w-0 px-2 pb-2 text-sm text-foreground">
      <div data-drag-handle="" className="mb-2 flex items-center gap-2 border-b bg-background py-1">
        <strong className="mr-auto font-medium">{actionLabel(action, result.picture)}</strong>
        {local && <span className="text-xs text-muted-foreground">本地处理</span>}
        {text && (
          <Button
            variant="ghost"
            size="xs"
            onClick={async () => {
              try {
                await copyText(text);
                setCopy('已复制');
              } catch {
                setCopy('复制失败');
              }
            }}
          >
            {copy === '已复制' ? <Check /> : <Copy />}
            {copy || (action === 'markdown' ? '复制 Markdown' : '复制')}
          </Button>
        )}
        {pending ? (
          <Button size="xs" variant="ghost" onClick={stop}>
            停止
          </Button>
        ) : (
          <Button
            size="icon-xs"
            variant="ghost"
            aria-label="关闭结果"
            title="关闭结果"
            onClick={dismiss}
          >
            <X />
          </Button>
        )}
      </div>
      <ScrollArea className={launcher ? 'max-h-96' : 'max-h-44'}>
        {result.fromOcr && (
          <p className="mb-2 text-xs text-muted-foreground">
            当前模型仅处理本机识别的文字，图片排版可能有遗漏。
          </p>
        )}
        {pending && (
          <output className="flex items-center gap-2 py-2 text-muted-foreground">
            <Spinner />
            正在处理…
          </output>
        )}
        {error && (
          <p role="alert" className="wrap-anywhere text-destructive">
            {error}
          </p>
        )}
        {text &&
          (action === 'ocr' ? (
            <p className="font-sans leading-relaxed wrap-anywhere whitespace-pre-wrap">{text}</p>
          ) : action === 'format' ? (
            <pre className="wrap-anywhere whitespace-pre-wrap">{text}</pre>
          ) : (
            <RichText text={text} />
          ))}
        <MessageImages pictures={pictures} />
      </ScrollArea>
    </section>
  );
}
