import { Switch } from '@atd/ui/components/switch';
import { Question } from './question';
import { useState } from 'react';
import {
  Check,
  Globe,
  Clipboard,
  ChevronRight,
  ShieldCheck,
  ShieldQuestion,
  ShieldAlert,
} from 'lucide-react';

const modes = {
  ask: [
    ShieldQuestion,
    '手动批准',
    '允许读取工作区。访问桌面等外部目录、写入文件或运行命令前询问。',
  ],
  auto: [
    ShieldCheck,
    '自动批准',
    '模型根据请求检查文件编辑、搜索等操作。存在风险、无法判断或运行命令时询问。',
  ],
  full: [
    ShieldAlert,
    '完全权限',
    '普通会话直接执行已授权的工具和设置变更，可修改工作区外的文件。编排中的人工审批仍需确认。',
  ],
};
export function Permissions({ spaces, spaceAction, busy, selectTab, clipboard, setClipboard }) {
  const [question, ask] = useState(null);
  const permission = spaces.permission || 'ask';
  return (
    <>
      <Question question={question} close={() => ask(null)} />
      <p className="text-xs leading-5 text-muted-foreground">
        所有会话共用此设置，包括未选择工作区的会话。新请求立即生效，已暂停的任务不会自动提高权限。
      </p>
      <div className="divide-y overflow-hidden rounded-2xl border">
        {Object.entries(modes).map(([mode, [Icon, title, description]]) => (
          <button
            key={mode}
            className="flex w-full items-center gap-3 p-4 text-left enabled:hover:bg-muted aria-pressed:bg-ring/5"
            aria-pressed={permission === mode}
            aria-label={title}
            disabled={busy}
            onClick={() => {
              if (mode === permission) return;
              if (mode !== 'full') return spaceAction('mode', '', mode);
              ask({
                title: '允许完全权限？',
                text: '所有会话的新请求都可以直接运行命令、修改文件、操作浏览器及更改模型和自动化设置。系统权限和 Bot 授权仍有效，已有待审批请求不会自动放行。',
                action: '允许完全权限',
                answer: (ok) => {
                  if (ok) spaceAction('mode', '', mode);
                },
              });
            }}
          >
            <Icon className="size-4 shrink-0" />
            <span className="min-w-0 flex-1">
              {title}
              <small className="mt-1 block text-xs leading-5 text-muted-foreground">
                {description}
              </small>
            </span>
            {permission === mode && <Check className="size-4 shrink-0 text-ring" />}
          </button>
        ))}
      </div>
      <div className="divide-y overflow-hidden rounded-2xl border text-sm">
        <label htmlFor="permission-clipboard" className="flex items-center gap-3 p-4">
          <Clipboard className="size-4 shrink-0" />
          <span className="min-w-0 flex-1">
            剪贴板读取
            <small className="mt-1 block text-xs leading-5 text-muted-foreground">
              唤起快捷输入框时读取一次，在本机推荐操作。
            </small>
          </span>
          <Switch
            id="permission-clipboard"
            aria-label="剪贴板读取"
            checked={clipboard}
            onCheckedChange={setClipboard}
            disabled={busy}
          />
        </label>
        <button
          disabled={busy}
          onClick={() => selectTab('浏览器')}
          className="flex w-full items-center gap-3 p-4 text-left hover:bg-muted"
        >
          <Globe className="size-4" />
          <span className="flex-1">浏览器连接与授权</span>
          <ChevronRight className="size-4 text-muted-foreground" />
        </button>
      </div>
    </>
  );
}
