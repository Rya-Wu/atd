import { ChatImage } from './chat-image';
import { embeddedImage } from './image-source';
import { Flowchart } from './flowchart';
import { createContext, memo, useContext, useState } from 'react';
import { post } from './bridge';
import { documentPlugins } from './document-preview';
import { Check, Copy } from 'lucide-react';
import {
  CodeBlockCopyButton,
  Streamdown,
  useIsCodeFenceIncomplete,
  defaultUrlTransform,
} from 'streamdown';
import { Button } from '@atd/ui/components/button';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { cn } from '@atd/ui/lib/utils';

const elements = [
  'span',
  'a',
  'img',
  'p',
  'pre',
  'code',
  'strong',
  'em',
  'del',
  'ul',
  'ol',
  'li',
  'table',
  'thead',
  'tbody',
  'th',
  'td',
  'tr',
  'blockquote',
  'br',
  'hr',
  'h1',
  'h2',
  'h3',
  'h4',
  'h5',
  'h6',
  'sup',
  'sub',
];
const noHtml = [];
const icons = { CopyIcon: Copy, CheckIcon: Check };
const translations = { copyCode: '复制代码', copied: '已复制' };

function foldCode(source, label) {
  // Never treat a model's language tag as proof that removing breaks is safe.
  if (label.toLowerCase() === 'json') {
    try {
      JSON.parse(source);
      const display = source.replace(/[\r\n]+[ \t]*/g, '');
      return { source, display, copy: display };
    } catch {
      // Invalid JSON and commented snippets keep their source unchanged.
    }
  }
  return { source, display: source.replace(/\r?\n[ \t]*/g, ' ↵ '), copy: source };
}

function CodeFence({ children, className }) {
  const incomplete = useIsCodeFenceIncomplete();
  const [failed, setFailed] = useState(false);
  const [preview, setPreview] = useState(null);
  // Remove the single newline Markdown adds to a fenced block, preserving indentation.
  const source = typeof children === 'string' ? children.replace(/\n$/, '') : null;
  const label = className?.replace(/^language-/, '') || '代码';
  const flow = label === 'flowchart' && !incomplete;
  const canFold = !flow && !incomplete && source?.includes('\n');
  const folded = canFold && preview?.source === source ? preview : null;
  const code = (
    <ScrollArea orientation="horizontal">
      <pre className="@2xl:text-compact px-3 pt-1 pb-3 font-mono text-xs leading-5">
        <code>{folded?.display ?? source ?? children}</code>
      </pre>
    </ScrollArea>
  );
  return (
    <div className="min-w-0 rounded-xl bg-muted" dir="ltr">
      <div className="flex min-h-8 items-center gap-2 px-3 pt-1 text-xs text-muted-foreground select-none">
        <span className="mr-auto truncate font-mono" title={label}>
          {flow ? '流程图' : label}
        </span>
        {failed && <output className="text-destructive">请选中代码后按 Ctrl+C</output>}
        {canFold && (
          <Button
            variant="ghost"
            size="xs"
            aria-pressed={!!folded}
            onClick={() => setPreview(folded ? null : foldCode(source, label))}
          >
            {folded ? '换行格式化' : '折叠为一行'}
          </Button>
        )}
        <Button asChild variant="ghost" size="icon-xs">
          <CodeBlockCopyButton
            key={folded ? 'folded' : 'expanded'}
            code={folded?.copy ?? source}
            disabled={incomplete || !source}
            title={folded && folded.copy !== source ? '复制单行 JSON' : '复制代码'}
            onCopy={() => {
              setFailed(false);
              post('clipboardUsed');
            }}
            onError={() => setFailed(true)}
          />
        </Button>
      </div>
      {flow && <Flowchart source={source} />}
      {flow ? (
        <details>
          <summary className="cursor-pointer px-3 py-2 text-xs text-muted-foreground">
            查看源数据
          </summary>
          {code}
        </details>
      ) : (
        code
      )}
    </div>
  );
}

function cellAlign(node) {
  const align = node?.properties?.align;
  return align === 'right' ? 'text-right' : align === 'center' ? 'text-center' : 'text-left';
}

function chatUrl(url, key, node) {
  if (key === 'src' && node.tagName === 'img' && embeddedImage(url)) return url;
  return defaultUrlTransform(url, key, node);
}

const components = {
  a: ({ children, href }) => (
    <span>
      {children}
      {/^https?:\/\//i.test(href) && href !== children && (
        <span className="text-sm wrap-anywhere text-muted-foreground">（{href}）</span>
      )}
    </span>
  ),
  img: ({ alt, src }) => <ChatImage src={src} alt={alt} />,
  table: ({ children }) => (
    <ScrollArea orientation="horizontal" className="max-w-full rounded-xl border bg-background">
      <table className="text-compact w-full leading-5 tabular-nums @2xl:text-sm">{children}</table>
    </ScrollArea>
  ),
  th: ({ children, node }) => (
    <th scope="col" className={cn('min-w-20 bg-muted px-3 py-2 font-medium', cellAlign(node))}>
      {children}
    </th>
  ),
  td: ({ children, node }) => (
    <td className={cn('min-w-20 border-t px-3 py-2 align-top', cellAlign(node))}>{children}</td>
  ),
  code: CodeFence,
  inlineCode: ({ children }) => (
    <code className="@2xl:text-compact rounded-sm bg-muted px-1 font-mono text-xs">{children}</code>
  ),
  h1: ({ children }) => <h1 className="text-base font-semibold @2xl:text-lg">{children}</h1>,
  h2: ({ children }) => <h2 className="text-reading font-semibold @2xl:text-base">{children}</h2>,
  h3: ({ children }) => <h3 className="font-semibold">{children}</h3>,
  ul: ({ children }) => (
    <ul className="list-disc space-y-1 ps-5 marker:text-muted-foreground">{children}</ul>
  ),
  ol: ({ children, start }) => (
    <ol start={start} className="list-decimal space-y-1 ps-6 marker:text-muted-foreground">
      {children}
    </ol>
  ),
  li: ({ children }) => <li className="space-y-1">{children}</li>,
  blockquote: ({ children }) => (
    <blockquote className="space-y-2 border-s-2 ps-3 text-muted-foreground">{children}</blockquote>
  ),
};
const Mark = createContext(null);

function SourceRun({ children, ...props }) {
  const mark = useContext(Mark);
  const from = Number(props['data-md-start']);
  const to = Number(props['data-md-end']);
  if (!Number.isFinite(from) || !Number.isFinite(to)) return <span>{children}</span>;
  const run = {
    'data-md-start': from,
    'data-md-end': to,
    'data-block-start': props['data-block-start'],
    'data-block-end': props['data-block-end'],
  };
  if (!Number.isInteger(mark?.start) || mark.end <= from || mark.start >= to)
    return <span {...run}>{children}</span>;
  const start = Math.max(0, mark.start - from);
  const end = Math.min(to - from, mark.end - from);
  if (typeof children !== 'string' || children.length !== to - from)
    return <span {...run}>{children}</span>;
  return (
    <span {...run}>
      {children.slice(0, start)}
      {mark.replacement ?? (
        <mark className="bg-ring/10 text-foreground">{children.slice(start, end)}</mark>
      )}
      {children.slice(end)}
    </span>
  );
}

const documentComponents = { ...components, span: SourceRun, img: ({ alt }) => <span>{alt}</span> };

export function DocumentText({ text, mark }) {
  return (
    <Mark.Provider value={mark}>
      <RichText text={text} documentMode />
    </Mark.Provider>
  );
}

export const RichText = memo(function RichText({ text, streaming = false, documentMode = false }) {
  return (
    <Streamdown
      className="@container max-w-full min-w-0 space-y-3 wrap-anywhere"
      mode={documentMode ? 'static' : 'streaming'}
      normalizeHtmlIndentation={documentMode ? false : undefined}
      isAnimating={streaming}
      animated={false}
      parseIncompleteMarkdown={streaming}
      allowedElements={elements}
      rehypePlugins={documentMode ? documentPlugins : noHtml}
      urlTransform={documentMode ? defaultUrlTransform : chatUrl}
      skipHtml
      components={documentMode ? documentComponents : components}
      icons={icons}
      translations={translations}
      controls={false}
    >
      {text}
    </Streamdown>
  );
});
