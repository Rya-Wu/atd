import { useContext, useState } from 'react';
import { PreviewContext } from './preview-files';

import { Check, Copy, Expand, ImageOff, Maximize, Minimize, X } from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogTitle,
  DialogTrigger,
} from '@atd/ui/components/dialog';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { cn } from '@atd/ui/lib/utils';
import { copyText } from './bridge';
import { embeddedImage } from './image-source';

// Keep remote references inert. Opening a conversation must never contact a third party.
function ImageFallback({ alt, src }) {
  const remote = /^https?:\/\//i.test(src);
  const [status, setStatus] = useState('');
  return (
    <span className="inline-flex max-w-full items-center gap-2 rounded-xl border px-3 py-2 align-middle text-xs text-muted-foreground">
      <ImageOff className="size-4 shrink-0" />
      <span className="min-w-0 truncate" title={alt}>
        {alt ? alt + ' · ' : ''}
        {remote ? '外部图片' : '图片无法显示'}
      </span>
      {remote && (
        <Button
          variant="ghost"
          size="xs"
          title={src}
          onClick={async () => {
            try {
              await copyText(src);
              setStatus('已复制');
            } catch {
              setStatus('复制失败');
            }
            setTimeout(() => setStatus(''), 1500);
          }}
        >
          {status === '已复制' ? <Check /> : <Copy />}
          {status || '复制链接'}
        </Button>
      )}
    </span>
  );
}

const sizes = {
  tile: 'size-full',
  launcher: 'h-12 w-16',
  draft: 'max-h-20 max-w-32 sm:max-h-24 sm:max-w-40',
  user: 'max-h-44 max-w-full @sm:max-h-60 @sm:max-w-80',
  assistant: 'max-h-72 max-w-full @sm:max-h-96 @xl:max-w-lg',
};

export function ChatImage({ src, alt, kind = 'assistant', onPreview, user = false }) {
  const preview = useContext(PreviewContext);
  const [failed, fail] = useState('');
  const [actual, zoom] = useState(false);
  const [dimensions, measure] = useState('');
  if (
    (!embeddedImage(src) && !(['draft', 'launcher'].includes(kind) && src?.startsWith('blob:'))) ||
    failed === src
  )
    return <ImageFallback alt={alt} src={src} />;
  const title = alt || '图片';
  if (preview && embeddedImage(src)) {
    const input = kind === 'user' || kind === 'draft' || kind === 'launcher' || user;
    return (
      <button
        type="button"
        aria-label={'查看' + title}
        className={cn(
          'inline-flex w-fit max-w-full cursor-zoom-in overflow-hidden rounded-xl border bg-muted align-middle',
          kind === 'tile' && 'aspect-video w-full',
        )}
        onClick={() => preview.open({ name: input ? '输入图片' : '回复图片', src, input })}
      >
        <img
          src={src}
          alt={title}
          className={cn('block object-contain', sizes[kind])}
          onError={() => fail(src)}
        />
      </button>
    );
  }
  return (
    <Dialog
      onOpenChange={(open) => {
        if (open) zoom(false);
        onPreview?.(open);
      }}
    >
      <DialogTrigger asChild>
        <Button
          aria-label={'查看' + title}
          title="点击放大"
          variant="ghost"
          className={cn(
            'group/image relative inline-flex h-auto min-h-12 w-fit max-w-full min-w-12 cursor-zoom-in overflow-hidden rounded-xl border bg-muted p-0 align-middle shadow-xs',
            kind === 'tile' && 'aspect-video w-full',
          )}
        >
          <img
            src={src}
            alt={title}
            className={cn('block object-contain', sizes[kind])}
            onError={() => fail(src)}
            onLoad={({ currentTarget: img }) =>
              measure(img.naturalWidth + ' × ' + img.naturalHeight)
            }
          />
          <span className="absolute right-2 bottom-2 hidden rounded-lg bg-background/90 p-1.5 text-foreground shadow-sm group-hover/image:inline-flex group-focus-visible/image:inline-flex">
            <Expand className="size-3.5" />
          </span>
        </Button>
      </DialogTrigger>
      <DialogContent
        className="flex max-w-6xl flex-col gap-2 bg-background p-3"
        showCloseButton={false}
        aria-describedby={undefined}
        onClick={(e) => e.stopPropagation()}
        onContextMenu={(e) => e.stopPropagation()}
      >
        <div className="relative flex min-w-0 shrink-0 items-center gap-2">
          <DialogTitle className="min-w-0 truncate text-sm">{title}</DialogTitle>
          <span className="mr-auto shrink-0 text-xs text-muted-foreground tabular-nums">
            <span className="hidden sm:inline">{dimensions}</span>
          </span>
          <Button variant="secondary" size="sm" aria-pressed={actual} onClick={() => zoom(!actual)}>
            {actual ? <Minimize /> : <Maximize />}
            {actual ? '适应窗口' : '原始大小'}
          </Button>
          <DialogClose asChild>
            <Button variant="ghost" size="icon-sm" aria-label="关闭图片预览">
              <X />
            </Button>
          </DialogClose>
        </div>
        <ScrollArea orientation="both" gutter="none" className="rounded-lg bg-muted">
          <img
            alt={title}
            src={src}
            className={actual ? 'mx-auto max-w-none' : 'chat-image-fit mx-auto object-contain'}
          />
        </ScrollArea>
      </DialogContent>
    </Dialog>
  );
}

export function MessageImages({ pictures, user = false }) {
  if (!pictures?.length) return null;
  const gallery = pictures.length > 1;
  return (
    <div className={gallery ? 'grid w-full min-w-0 grid-cols-2 gap-2' : 'flex max-w-full'}>
      {pictures.map((src, i) => (
        <ChatImage
          key={i}
          user={user}
          src={src}
          kind={gallery ? 'tile' : user ? 'user' : 'assistant'}
          alt={(user ? '发送的图片' : '模型生成的图片') + (gallery ? ' ' + (i + 1) : '')}
        />
      ))}
    </div>
  );
}
