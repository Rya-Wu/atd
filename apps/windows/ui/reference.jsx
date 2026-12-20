import { ChevronDown, FileText, Globe, Link, X } from 'lucide-react';
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@atd/ui/components/collapsible';
import { Button } from '@atd/ui/components/button';
import { ScrollArea } from '@atd/ui/components/scroll-area';

import { ChatLink, LinkedText } from './preview-links';
import { webAddress } from './reference-text';
export function Reference({ text, source, label, onRemove, busy }) {
  const address = webAddress(text.trim());
  const site = address || source;
  const Icon = address ? Link : site ? Globe : FileText;
  const heading =
    address ||
    (site && site !== '网页摘录' ? site : text.trimStart().split('\n', 1)[0].slice(0, 96));
  const kind = address
    ? '网页链接'
    : site
      ? '网页摘录'
      : label === '选区'
        ? label
        : text.length >= 280
          ? '长文本'
          : label || '引用文本';
  return (
    <Collapsible className="group/ref w-full min-w-0 rounded-xl border bg-background text-sm">
      <div className="flex min-w-0 items-center gap-1 pr-1.5">
        {address ? (
          <div className="min-w-0 flex-1 truncate px-3 py-2">
            <ChatLink href={text.trim()}>{address}</ChatLink>
          </div>
        ) : (
          <CollapsibleTrigger asChild>
            <Button
              variant="ghost"
              size="sm"
              className="h-auto min-w-0 flex-1 justify-start gap-2.5 rounded-xl px-2.5 py-2 text-left font-normal"
              aria-label={'展开或收起' + kind}
            >
              <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-muted text-muted-foreground">
                <Icon className="size-4" />
              </span>
              <span className="grid min-w-0 flex-1 gap-0.5">
                <span className="truncate text-sm leading-5 font-medium">{heading || kind}</span>
                <span className="truncate text-xs leading-4 text-muted-foreground">
                  {kind} · {text.length.toLocaleString()} 字符
                </span>
              </span>
              <ChevronDown className="size-3.5 shrink-0 text-muted-foreground group-data-[state=open]/ref:rotate-180" />
            </Button>
          </CollapsibleTrigger>
        )}
        {onRemove && (
          <Button
            size="icon-xs"
            variant="ghost"
            disabled={busy}
            aria-label="移除引用"
            title="移除引用"
            onClick={onRemove}
          >
            <X />
          </Button>
        )}
      </div>
      <CollapsibleContent>
        <ScrollArea className={onRemove ? 'max-h-32' : 'max-h-64'}>
          <p className="border-t px-3 py-2 text-sm leading-6 wrap-anywhere whitespace-pre-wrap text-foreground select-text">
            <LinkedText>{text}</LinkedText>
          </p>
        </ScrollArea>
      </CollapsibleContent>
    </Collapsible>
  );
}
