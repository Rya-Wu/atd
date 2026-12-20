import { useState, useEffect, useImperativeHandle } from 'react';
import {
  ArrowUp,
  ArrowRight,
  Folder,
  FolderOpen,
  ChevronRight,
  HardDrive,
  House,
  Download,
  FileText,
  Monitor,
} from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import { Input } from '@atd/ui/components/input';
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from '@atd/ui/components/dialog';
import {
  Command,
  CommandInput,
  CommandList,
  CommandEmpty,
  CommandItem,
  CommandShortcut,
} from '@atd/ui/components/command';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Spinner } from '@atd/ui/components/spinner';
import { post } from './bridge';

const icons = { 个人目录: House, 文档: FileText, 桌面: Monitor, 下载: Download };
let sequence = 0;
function normalize(path) {
  return path.replaceAll('/', '\\').replace(/\\+$/, '').toLowerCase();
}
export function WorkspacePicker({ ref, spaces, choose, close }) {
  const [places, setPlaces] = useState([]);
  const [page, setPage] = useState(null);
  const [pending, setPending] = useState(-1);
  const [address, setAddress] = useState('');
  const [error, warn] = useState('');
  const [query, filter] = useState('');
  function browse(path) {
    const request = ++sequence;
    setPending(request);
    setAddress(path);
    warn('');
    post('folders', path, { request });
  }
  useEffect(() => {
    post('folders', '', { request: 0 });
  }, []);
  useImperativeHandle(ref, () => (listing) => {
    if (!pending || listing.request !== Math.max(0, pending)) return;
    if (listing.places) {
      setPlaces(listing.places);
      if (listing.places.length) browse(listing.places[0].path);
      else setPending(0);
      return;
    }
    setPending(0);
    if (listing.error) {
      warn(listing.error);
      return;
    }
    setAddress(listing.path);
    setPage(listing);
    filter('');
  });
  const path = page?.path || '';
  const same = address === path;
  const exists = spaces.items.some((item) => normalize(item.folder) === normalize(path));
  const matches = (page?.dirs || []).filter((name) =>
    name.toLowerCase().includes(query.toLowerCase()),
  );
  return (
    <Dialog
      open
      onOpenChange={(value) => {
        if (!value) close();
      }}
    >
      <DialogContent
        overlayClassName="bg-foreground/15"
        className="flex max-w-2xl flex-col gap-0 bg-background p-0"
      >
        <DialogHeader className="shrink-0 px-5 py-4 text-left">
          <DialogTitle>新增工作区</DialogTitle>
          <DialogDescription>打开项目文件夹，或粘贴本机路径后按 Enter。</DialogDescription>
        </DialogHeader>
        <div className="flex h-80 min-h-0 border-y">
          <ScrollArea className="w-28 shrink-0 border-r bg-muted/40 sm:w-36" gutter="none">
            <nav aria-label="常用位置" className="grid gap-1 p-2">
              {places.map(({ label, path: target }) => {
                const Icon = icons[label] || HardDrive;
                return (
                  <Button
                    key={label}
                    size="sm"
                    variant="ghost"
                    disabled={!!pending}
                    className="justify-start gap-2 px-2 text-xs aria-pressed:bg-accent"
                    aria-pressed={target === path}
                    title={target}
                    onClick={() => browse(target)}
                  >
                    <Icon />
                    {label}
                  </Button>
                );
              })}
            </nav>
          </ScrollArea>
          <div className="flex min-w-0 flex-1 flex-col gap-1 p-2">
            <form
              className="flex items-center gap-1"
              onSubmit={(e) => {
                e.preventDefault();
                if (!pending && address.trim())
                  browse(address.trim().replace(/^"|"$/g, '').replaceAll('/', '\\'));
              }}
            >
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                title="上一级"
                aria-label="上一级"
                disabled={!!pending || !page?.parent}
                onClick={() => browse(page.parent)}
              >
                <ArrowUp />
              </Button>
              <Input
                aria-label="文件夹路径"
                className="min-w-0 flex-1"
                value={address}
                onChange={(e) => setAddress(e.target.value)}
                disabled={!!pending}
              />
              <Button
                type="submit"
                size="icon-sm"
                variant="ghost"
                aria-label="前往"
                title="前往"
                disabled={!!pending || !address.trim()}
              >
                <ArrowRight />
              </Button>
            </form>
            {pending ? (
              <output className="m-auto flex items-center gap-2 text-muted-foreground">
                <Spinner />
                正在读取…
              </output>
            ) : error ? (
              <p role="alert" className="p-3 text-destructive">
                {error}
              </p>
            ) : (
              <Command key={path} shouldFilter={false} className="min-h-0 flex-1 rounded-xl">
                <CommandInput placeholder="搜索当前目录" value={query} onValueChange={filter} />
                <CommandList gutter="none" className="min-h-0 flex-1">
                  <CommandEmpty>{query ? '未找到匹配的文件夹' : '没有子文件夹'}</CommandEmpty>
                  {matches.slice(0, 200).map((name) => (
                    <CommandItem
                      key={name}
                      value={name}
                      onSelect={() => browse(path.replace(/\\+$/, '') + '\\' + name)}
                      className="gap-2"
                    >
                      <Folder className="shrink-0 text-muted-foreground" />
                      <span className="truncate">{name}</span>
                      <CommandShortcut>
                        <ChevronRight />
                      </CommandShortcut>
                    </CommandItem>
                  ))}
                  {matches.length > 200 && (
                    <p className="p-2 text-xs text-muted-foreground">
                      仅显示前 200 项，请搜索缩小范围。
                    </p>
                  )}
                </CommandList>
              </Command>
            )}
          </div>
        </div>
        <DialogFooter className="shrink-0 items-center gap-2 px-4 py-3">
          <span
            className="mr-auto flex min-w-0 items-center gap-2 text-xs text-muted-foreground"
            title={path}
          >
            <FolderOpen className="size-4 shrink-0" />
            <span className="truncate">
              {pending
                ? '读取中'
                : !same || error
                  ? '请先打开目录'
                  : exists
                    ? '已添加此工作区'
                    : path.split(/[\\/]/).filter(Boolean).at(-1) || path}
            </span>
          </span>
          <Button size="sm" variant="ghost" onClick={close}>
            取消
          </Button>
          <Button
            size="sm"
            disabled={!same || !!error || !!pending || !page?.parent || exists}
            onClick={() => choose(path)}
          >
            添加工作区
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
