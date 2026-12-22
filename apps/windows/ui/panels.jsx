import { Button } from './hint-button';
import { cn } from '@atd/ui/lib/utils';
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DialogHeader,
  DialogDescription,
} from '@atd/ui/components/dialog';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { useState } from 'react';
import logo from '../brand/128.png';
import {
  Command,
  CommandInput,
  CommandList,
  CommandEmpty,
  CommandItem,
} from '@atd/ui/components/command';
import {
  Globe,
  FolderOpen,
  Image,
  Clock3,
  BookOpenText,
  Bot,
  Keyboard,
  Languages,
  ListChecks,
  MessageSquare,
  ScanText,
  Search,
  Settings2,
  Sparkles,
  TextQuote,
  ShieldCheck,
  SlidersHorizontal,
  Cpu,
  Plug,
} from 'lucide-react';
import { Settings } from './settings';
import { ConversationStatus, MessageTime } from './history';
import { useMessageClock } from './message-time';
export { Sidebar } from './history';
const panels = {
  设置: [Settings2, '管理偏好、权限、模型、SKILL 和 MCP。'],
  Bot: [Bot, '配置角色、自动分配规则和可用工具。'],
  自动化: [Clock3, '预览后再启用。任务仅在 Piu 运行时触发。'],

  搜索对话: [Search, '按标题查找最近的对话。'],
  快捷处理: [TextQuote, '选择操作后，立即将所选内容发送给模型。'],
};
const tabs = [
  ['设置', SlidersHorizontal, '常规'],
  ['快捷键', Keyboard, '快捷键'],
  ['权限', ShieldCheck, '权限'],
  ['浏览器', Globe, '浏览器'],
  ['模型设置', Cpu, '模型'],
  ['Skills', Sparkles, 'Skills'],
  ['MCP', Plug, 'MCP'],
];
export function Panels(props) {
  return props.modal ? <Panel key={props.modal} {...props} /> : null;
}
function Panel({
  modal,
  open,
  info,
  notice,
  jobs,
  turnStates,
  go,
  selection,
  selectedFile,
  applySelection,
  dismissSelection,
  image,
  blocked,
  canBrowse,
  failure,
  clipboard,
  setClipboard,
  launcher,
  shortcuts: bindings,
  ...settings
}) {
  const preferences = tabs.some(([name]) => name === modal);
  const [tab, select] = useState(modal);
  const title = preferences ? '设置' : modal;
  const [Icon, detail] = panels[title];
  const selecting = modal === '快捷处理';
  const now = useMessageClock(modal === '搜索对话');
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v) open('');
      }}
    >
      <DialogContent
        key={modal}
        onOpenAutoFocus={(event) => {
          if (!selecting) return;
          const first = document.querySelector('[data-selection-action]:enabled');
          if (first) {
            event.preventDefault();
            first.focus();
          }
        }}
        onEscapeKeyDown={(e) => {
          if (document.querySelector('[data-recording="true"]')) {
            e.preventDefault();
            return;
          }
          if (selecting && !e.isComposing) {
            e.preventDefault();
            open('');
            dismissSelection();
          }
        }}
        onKeyDown={(e) => {
          if (
            selecting &&
            !e.nativeEvent.isComposing &&
            !e.ctrlKey &&
            !e.altKey &&
            !e.metaKey &&
            !e.repeat &&
            ['1', '2', '3'].includes(e.key)
          ) {
            e.preventDefault();
            e.currentTarget.querySelectorAll('[data-selection-action]')[Number(e.key) - 1]?.click();
          }
        }}

        className={cn(
          'flex min-w-0 flex-col gap-0 bg-background p-0',
          selecting
            ? 'w-72 max-w-full rounded-2xl border shadow-xl sm:max-w-72'
            : launcher
              ? 'size-full max-h-full max-w-none rounded-none data-open:animate-none'
              : preferences
                ? 'h-11/12 max-h-11/12 border shadow-xl sm:max-w-4xl'
                : 'max-h-11/12 border shadow-xl sm:max-w-2xl',
        )}
      >
        <DialogHeader
          className={
            selecting
              ? 'h-11 justify-center border-b px-4 text-left'
              : 'h-14 justify-center border-b px-5 pr-12 text-left'
          }
        >
          <DialogTitle className="flex items-center gap-2 text-base">
            {selecting ? (
              <>
                <img src={logo} className="size-5" alt="" />
                Piu
              </>
            ) : (
              <>
                <Icon className="size-4 text-muted-foreground" />
                {title}
              </>
            )}
          </DialogTitle>
          <DialogDescription className="sr-only">{detail}</DialogDescription>
        </DialogHeader>
        <div
          className={
            preferences ? 'flex min-h-0 flex-1 flex-col sm:flex-row' : 'flex min-h-0 flex-col'
          }
        >
          {preferences && (
            <nav
              aria-label="设置菜单"
              className="grid shrink-0 grid-cols-4 gap-1 border-b bg-sidebar p-2 sm:flex sm:w-40 sm:flex-col sm:border-r sm:border-b-0 sm:p-3"
            >
              {tabs.map(([name, Glyph, label]) => (
                <Button
                  key={name}
                  size="sm"
                  className="min-w-0 rounded-full px-1 aria-pressed:bg-background sm:h-9 sm:w-full sm:justify-start sm:px-3"
                  variant="ghost"
                  aria-pressed={tab === name}
                  onClick={() => {
                    if (name !== tab) {
                      notice('');
                      select(name);
                    }
                  }}
                >
                  <Glyph className="hidden sm:block" />
                  {label}
                </Button>
              ))}
            </nav>
          )}
          <div className="flex min-h-0 min-w-0 flex-1 flex-col">
            {info && (
              <ScrollArea
                className={cn(
                  'max-h-20 shrink-0 bg-muted',
                  failure === info && 'bg-destructive/10 text-destructive',
                )}
                gutter="none"
              >
                <p
                  role={failure === info ? 'alert' : 'status'}
                  className="px-5 py-2 text-xs leading-5 wrap-anywhere"
                >
                  {info}
                </p>
              </ScrollArea>
            )}
            <ScrollArea
              key={tab}
              className={preferences ? 'min-h-0 flex-1' : 'min-h-0'}
              gutter="none"
            >
              <div
                className={cn('grid min-w-0 gap-3 px-5 pt-4', selecting ? 'gap-0 p-1.5' : 'pb-4')}
              >
                {preferences && !['Skills', 'MCP', '浏览器', '模型设置'].includes(tab) && (
                  <h2 className="text-lg font-semibold">{tabs.find(([key]) => key === tab)[2]}</h2>
                )}
                {selecting ? (
                  <div className="grid gap-0.5">
                    {[
                      ...(selection === null
                        ? [
                            [ScanText, '框选识字', 'extract'],
                            [Image, '框选图片', 'captureSelection'],
                            [FolderOpen, '选择本地文件', 'chooseFile'],
                          ]
                        : selection === ''
                          ? [
                              [ScanText, '提取文字', 'extract'],
                              [Languages, '翻译图片', 'translate'],
                              [Image, '描述图片', 'explain'],
                            ]
                          : selectedFile
                            ? [
                                [ListChecks, '总结文件', 'summary'],
                                [Languages, '翻译文件', 'translate'],
                                [BookOpenText, '提取关键信息', 'highlights'],
                              ]
                            : [
                                [Languages, '翻译', 'translate'],
                                [BookOpenText, '解释内容', 'explain'],
                                [ListChecks, '总结要点', 'summary'],
                              ]),
                      ...(selection === null ? [] : [[MessageSquare, '在 Piu 中询问', 'ask']]),
                    ].map(([Glyph, label, op]) => (
                      <Button
                        key={op}
                        data-selection-action={op}
                        variant="ghost"
                        className="w-full justify-start gap-3 rounded-lg px-3 font-normal"
                        disabled={blocked || (selection === '' && !image)}
                        onClick={() => applySelection(op)}
                      >
                        <Glyph />
                        {label}
                      </Button>
                    ))}
                  </div>
                ) : modal === '搜索对话' ? (
                  <Command className="h-auto">
                    <CommandInput placeholder="搜索最近对话…" />
                    <CommandList className="max-h-52">
                      <CommandEmpty>没有匹配的对话</CommandEmpty>
                      {jobs.map(([name, key], i) => (
                        <CommandItem
                          value={name + ' ' + key}
                          key={key}
                          disabled={blocked && !canBrowse}
                          onSelect={() => go(i)}
                        >
                          <span className="flex size-4 shrink-0 items-center justify-center">
                            {turnStates[key] ? (
                              <ConversationStatus status={turnStates[key]} />
                            ) : (
                              <MessageSquare />
                            )}
                          </span>
                          <span className="min-w-0 flex-1 truncate" title={name}>
                            {name}
                          </span>
                          <MessageTime at={settings.spaces.messageTimes?.[key]} now={now} />
                        </CommandItem>
                      ))}
                    </CommandList>
                  </Command>
                ) : (
                  <Settings
                    {...{
                      modal: tab,
                      selectTab: select,
                      clipboard,
                      setClipboard,
                      shortcuts: bindings,
                      ...settings,
                    }}
                  />
                )}
              </div>
            </ScrollArea>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
