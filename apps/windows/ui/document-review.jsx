import { useLayoutEffect, useMemo, useRef, useState } from 'react';
import { diffChars, diffLines } from 'diff';
import { Check, Copy, PenLine, Square } from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Spinner } from '@atd/ui/components/spinner';
import {
  Tooltip,
  TooltipContent,
  TooltipProvider,
  TooltipTrigger,
} from '@atd/ui/components/tooltip';
import { copyText } from './bridge';
import { DocumentText } from './markdown';

function changes(before, after) {
  if (before === after) return [{ value: before }];
  const size = before.length + after.length;
  // jsdiff starts its timeout after tokenization. Bound the input as well as the search.
  if (size <= 32768) {
    const chars = diffChars(before, after, { maxEditLength: 512, timeout: 12 });
    if (chars) return chars;
  }
  if (size <= 131072) {
    const lines = diffLines(before, after, { maxEditLength: 128, timeout: 8 });
    if (lines) return lines;
  }
  return [
    { removed: true, value: before },
    { added: true, value: after },
  ];
}

export function Review({ review, stale, accept, dismiss, revise, stop }) {
  const { source, start, end, after, phase } = review;
  const ready = phase === 'ready';
  const before = source.slice(start, end);
  const parts = useMemo(() => (ready ? changes(before, after) : null), [ready, before, after]);
  const area = useRef(null);
  const target = useRef(null);
  const positioned = useRef(0);
  const [status, setStatus] = useState('');

  useLayoutEffect(() => {
    const viewport = area.current;
    function reveal() {
      if (!viewport.clientHeight || !target.current) return;
      observer.disconnect();
      if (Math.abs(viewport.scrollTop - positioned.current) > 1) return;
      const first = target.current.querySelector('del, ins') || target.current;
      const offset = first.getBoundingClientRect().top - viewport.getBoundingClientRect().top;
      viewport.scrollTop += offset - viewport.clientHeight / 4;
      positioned.current = viewport.scrollTop;
    }
    const observer = new ResizeObserver(reveal);
    observer.observe(viewport);
    reveal();
    return () => observer.disconnect();
  }, [ready, source, start, end]);

  async function copy() {
    try {
      await copyText(after);
      setStatus('已复制建议');
    } catch {
      setStatus('复制失败，请手动复制');
    }
  }

  const replacement = (
    <span ref={target}>
      {parts ? (
        parts.map((part, index) => {
          if (part.removed) return <del key={index}>{part.value}</del>;
          if (part.added) return <ins key={index}>{part.value}</ins>;
          return part.value;
        })
      ) : (
        <span className="bg-ring/10">{after || before}</span>
      )}
    </span>
  );
  return (
    <>
      {stale && (
        <p role="alert" className="text-xs leading-5 text-status-amber">
          原文已变更，建议已过期。
        </p>
      )}
      <ScrollArea className="flex-1" viewportRef={area} gutter="stable">
        <div
          data-revision=""
          className={review.inline ? 'p-1 wrap-anywhere' : 'whitespace-pre-wrap wrap-anywhere'}
        >
          {review.inline ? (
            <DocumentText text={source} mark={{ start, end, replacement }} />
          ) : (
            <>
              {source.slice(0, start)}
              {replacement}
              {source.slice(end)}
            </>
          )}
        </div>
      </ScrollArea>
      <div className="flex shrink-0 flex-wrap items-center justify-end gap-1.5 border-t pt-2 text-sm">
        {ready ? (
          <>
            {status && <output className="w-full text-xs text-muted-foreground">{status}</output>}
            {!stale && before === after && (
              <output className="w-full text-xs text-muted-foreground">内容未变更</output>
            )}
            <TooltipProvider delayDuration={350}>
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    aria-label="复制建议"
                    size="icon-sm"
                    variant="ghost"
                    className="mr-auto text-muted-foreground"
                    onClick={copy}
                  >
                    <Copy />
                  </Button>
                </TooltipTrigger>
                <TooltipContent>复制建议</TooltipContent>
              </Tooltip>
            </TooltipProvider>
            {!stale && (
              <Button aria-label="调整修改意见" variant="ghost" size="sm" onClick={revise}>
                <PenLine />
                调整
              </Button>
            )}
            <Button variant="outline" size="sm" onClick={dismiss}>
              放弃
            </Button>
            {!stale && (
              <Button size="sm" disabled={before === after} onClick={accept}>
                <Check />
                接受修改
              </Button>
            )}
          </>
        ) : (
          <>
            <output className="mr-auto flex items-center gap-2 text-xs text-muted-foreground">
              <Spinner className="size-3.5" />
              正在改写
            </output>
            <Button variant="outline" size="sm" onClick={stop}>
              <Square />
              停止
            </Button>
          </>
        )}
      </div>
    </>
  );
}
