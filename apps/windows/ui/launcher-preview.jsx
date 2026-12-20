import { useState } from 'react';
import { Clipboard, ChevronDown, ChevronUp, X } from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import { ChatImage } from './chat-image';

export function LauncherPreview({
  material,
  image,
  busy,
  reading,
  removeImage,
  removeText,
  onPreview,
}) {
  const [expanded, expand] = useState(false);
  const text = material?.text;
  const Toggle = expanded ? ChevronUp : ChevronDown;
  return (
    <section className="mx-1 mt-1 grid min-w-0 gap-1 rounded-xl bg-muted px-3 py-2">
      {text && (
        <div className="min-w-0">
          <div className="flex min-w-0 items-center gap-1 text-xs">
            <Clipboard className="size-3.5 shrink-0" />
            <span className="mr-auto truncate">
              {material.label || '引用'} · {material.source || '文本'}
            </span>
            <Button
              size="xs"
              variant="ghost"
              aria-expanded={expanded}
              onClick={() => expand(!expanded)}
            >
              {expanded ? '收起' : '展开'}
              <Toggle />
            </Button>
            <Button
              size="icon-xs"
              variant="ghost"
              aria-label="移除引用"
              disabled={busy}
              onClick={removeText}
            >
              <X />
            </Button>
          </div>
          <p
            className={
              expanded
                ? 'mt-1 max-h-28 overflow-y-auto overscroll-contain text-sm leading-5 wrap-anywhere whitespace-pre-wrap text-foreground select-text'
                : 'mt-1 line-clamp-2 text-sm leading-5 wrap-anywhere text-foreground select-text'
            }
          >
            {expanded ? text : text.trimStart().slice(0, 320)}
          </p>
        </div>
      )}
      {image && (
        <div className="flex min-w-0 items-center gap-3">
          <ChatImage src={image} alt="待发送的图片" kind="launcher" onPreview={onPreview} />
          <Button
            size="icon-xs"
            className="ml-auto"
            variant="ghost"
            aria-label="移除图片"
            disabled={busy || reading}
            onClick={removeImage}
          >
            <X />
          </Button>
        </div>
      )}
    </section>
  );
}
