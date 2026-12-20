import { useContext, useEffect, useMemo, useState } from 'react';
import DOMPurify from 'dompurify';
import {
  ChevronDown,
  Check,
  FileCode2,
  FileText,
  Globe,
  Image,
  Maximize2,
  Minimize2,
  X,
  ExternalLink,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import { Popover, PopoverContent, PopoverTrigger } from '@atd/ui/components/popover';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { query } from './bridge';
import { PreviewContext, htmlFile } from './preview-files';
import { DocumentText } from './markdown';
import { embeddedImage } from './image-source';

function Icon({ file }) {
  const Glyph = file.url ? Globe : file.src ? Image : htmlFile(file) ? FileCode2 : FileText;
  return <Glyph className="size-4 shrink-0" />;
}
export function FilePicker({ file }) {
  const { listFiles, open, page, openDocument } = useContext(PreviewContext);
  const [visible, show] = useState(false);
  const items = useMemo(() => (visible ? listFiles() : []), [visible, listFiles]);
  return (
    <Popover open={visible} onOpenChange={show}>
      <PopoverTrigger asChild>
        <Button
          variant="ghost"
          size="sm"
          className="max-w-full min-w-0"
          title={file.url || file.name}
        >
          <Icon file={file} />
          <span className="truncate">{file.name}</span>
          <ChevronDown />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="w-64 p-1">
        <ScrollArea className="max-h-72">
          {page.id > 0 && (
            <Button
              size="sm"
              className="w-full justify-start"
              variant="ghost"
              onClick={() => {
                show(false);
                openDocument();
              }}
            >
              <FileText />
              <span className="truncate">返回编辑 · {page.name}</span>
            </Button>
          )}
          {[true, false].map((input) => {
            const group = items.filter((entry) => !!entry.input === input);
            return (
              group.length > 0 && (
                <div key={String(input)}>
                  <div className="px-2 py-1 text-xs text-muted-foreground">
                    {input ? '输入与引用' : '输出与来源'}
                  </div>
                  {group.map((item, i) => (
                    <Button
                      key={i}
                      variant="ghost"
                      size="sm"
                      className="w-full justify-start"
                      title={item.url || item.name}
                      onClick={() => {
                        show(false);
                        open(item);
                      }}
                    >
                      <Icon file={item} />
                      <span className="truncate">{item.name}</span>
                      {(item.url
                        ? item.url === file.url
                        : item.src
                          ? item.src === file.src
                          : item.name === file.name &&
                            item.body === (file.original ?? file.body) &&
                            !!file.input === input) && <Check className="ml-auto" />}
                    </Button>
                  ))}
                </div>
              )
            );
          })}
        </ScrollArea>
      </PopoverContent>
    </Popover>
  );
}

function staticPage(body, remote) {
  const clean = DOMPurify.sanitize(body, {
    WHOLE_DOCUMENT: true,
    USE_PROFILES: { html: true, svg: true },
    FORBID_TAGS: [
      'meta',
      'base',
      'form',
      'input',
      'button',
      'select',
      'textarea',
      'link',
      'audio',
      'video',
      'iframe',
      'object',
      'embed',
      'a',
      ...(remote ? ['style'] : []),
    ],
    FORBID_ATTR: [
      'href',
      'srcset',
      'action',
      'formaction',
      'target',
      'xlink:href',
      ...(remote ? ['style'] : []),
    ],
  });
  return (
    "<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\"><style>body{font:15px/1.7 system-ui;overflow-wrap:anywhere;padding:12px;color:#20242b}img,svg{max-width:100%;height:auto}pre{white-space:pre-wrap}</style>" +
    clean
  );
}

function Html({ body, remote }) {
  const content = useMemo(() => staticPage(body, remote), [body, remote]);
  return (
    <iframe
      title={remote ? '网页只读预览' : 'HTML 静态预览'}
      sandbox=""
      referrerPolicy="no-referrer"
      className="min-h-0 w-full flex-1 border-0 bg-background"
      srcDoc={content}
    />
  );
}

function Website({ file }) {
  const [result, set] = useState(null);
  const [error, fail] = useState('');
  useEffect(() => query('previewWebsite', file.url, set), [file.url]);
  const external = () => query('openWebsite', file.url, (reply) => fail(reply.error || ''));
  return (
    <>
      <div className="flex items-center gap-2 border-b px-3 py-1 text-xs text-muted-foreground">
        <span className="min-w-0 flex-1 truncate" title={file.url}>
          {new URL(file.url).host}
        </span>
        <Button variant="ghost" size="xs" onClick={external}>
          浏览器打开
          <ExternalLink />
        </Button>
      </div>
      {error && <p role="alert">{error}</p>}
      {!result ? (
        <p className="p-4 text-sm">正在加载网页…</p>
      ) : result.error || !result.info ? (
        <div className="m-auto grid justify-items-center gap-3 p-6 text-center text-sm">
          <Globe />
          {result.error || '此网页没有可预览的内容'}
          <Button variant="outline" onClick={external}>
            浏览器打开
            <ExternalLink />
          </Button>
        </div>
      ) : (
        <Html remote body={result.info} />
      )}
    </>
  );
}

function Picture({ file }) {
  const [zoom, set] = useState(1);
  const [size, measure] = useState('');
  const [failed, fail] = useState(null);
  if (failed === file.src || !embeddedImage(file.src)) return <p className="p-4">图片无法显示</p>;
  return (
    <>
      <div className="flex items-center gap-1 border-b p-2 text-xs">
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label="缩小"
          disabled={zoom <= 0.5}
          onClick={() => set(zoom - 0.25)}
        >
          <ZoomOut />
        </Button>
        {Math.round(zoom * 100)}%
        <Button
          variant="ghost"
          size="icon-xs"
          aria-label="放大"
          disabled={zoom >= 5}
          onClick={() => set(zoom + 0.25)}
        >
          <ZoomIn />
        </Button>
        <span className="ml-auto text-muted-foreground">{size}</span>
        <Button variant="ghost" size="xs" onClick={() => set(1)}>
          适应窗口
        </Button>
      </div>
      <div className="flex min-h-0 flex-1 overflow-auto bg-muted">
        <img
          className="m-auto max-w-none shrink-0 object-contain"
          ref={(el) => {
            if (el) {
              el.style.width = zoom * 100 + '%';
              el.style.height = zoom * 100 + '%';
            }
          }}
          src={file.src}
          alt={file.name}
          onError={() => fail(file.src)}
          onLoad={({ currentTarget: img }) => measure(img.naturalWidth + ' × ' + img.naturalHeight)}
        />
      </div>
    </>
  );
}

export function PreviewPane({ file, wide, enlarge, close, canSplit, children }) {
  const [source, set] = useState(false);
  const [draft, receive] = useState(null);
  useEffect(() => {
    if (file.path) return query('previewInput', file.path, receive);
  }, [file.path]);
  const body = file.path ? draft?.info : file.body;
  const html = htmlFile(file);
  const markdown = /\.(md|markdown)$/i.test(file.name);
  return (
    <section className="flex h-full min-w-0 flex-col bg-background">
      <header className="flex items-center gap-1 border-b bg-sidebar px-2 py-2">
        <div className="min-w-0 flex-1">
          <FilePicker file={file} />
        </div>
        {canSplit && (
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={wide ? '还原分栏' : '展开预览'}
            onClick={() => enlarge(!wide)}
          >
            {wide ? <Minimize2 /> : <Maximize2 />}
          </Button>
        )}
        <Button variant="ghost" size="icon-sm" aria-label="收起预览" onClick={close}>
          <X />
        </Button>
      </header>
      {file.url ? (
        <Website file={file} />
      ) : file.src ? (
        <Picture file={file} />
      ) : file.path && (!draft || draft.error) ? (
        <p className="p-5 text-sm">{draft?.error || '正在读取附件…'}</p>
      ) : typeof body !== 'string' ? (
        <p className="p-5 text-sm">此记录只保留了文件名，无法预览内容。</p>
      ) : (
        <>
          {(html || markdown) && (
            <div className="flex gap-1 border-b p-2">
              <Button
                size="xs"
                variant={!source ? 'secondary' : 'ghost'}
                onClick={() => set(false)}
              >
                预览
              </Button>
              <Button size="xs" variant={source ? 'secondary' : 'ghost'} onClick={() => set(true)}>
                {html ? '源码' : '原文'}
              </Button>
            </div>
          )}
          {html && !source ? (
            <Html body={body} />
          ) : (
            <ScrollArea className="min-h-0 flex-1">
              <div className="p-4 text-sm">
                {markdown && !source ? (
                  <DocumentText text={body} />
                ) : (
                  <pre className="wrap-anywhere whitespace-pre-wrap">{body}</pre>
                )}
              </div>
            </ScrollArea>
          )}
        </>
      )}
      <div className="border-t px-3 py-1 text-xs text-muted-foreground">
        {file.url
          ? '网页 · 只读预览'
          : (file.input ? '输入 · ' : '输出 · ') +
            (html ? '静态 HTML' : file.src ? '图片' : '只读内容')}
      </div>
      {children}
    </section>
  );
}
