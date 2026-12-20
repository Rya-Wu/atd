import { useEffect, useState } from 'react';
import { FolderOpen, Globe, RefreshCw, Puzzle, ChevronDown } from 'lucide-react';
import { Button } from '@atd/ui/components/button';
import { post, query } from './bridge';

export function BrowserSettings() {
  const [state, setState] = useState('');
  const [version, refresh] = useState(0);
  useEffect(
    () =>
      query('browserStatus', '', ({ info, error }) => {
        if (error) return setState(error);
        try {
          const result = JSON.parse(info);
          if (typeof result?.connected !== 'boolean') throw Error();
          setState(result.connected ? '已连接' : '等待浏览器连接');
        } catch {
          setState('无法读取连接状态，请重试');
        }
      }),
    [version],
  );
  return (
    <>
      <div className="flex items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-semibold">浏览器</h2>
          <p className="mt-1 text-sm text-muted-foreground">助手随浏览器启动，断开后自动重连。</p>
        </div>
        <Button
          type="button"
          size="sm"
          variant="outline"
          disabled={!state}
          onClick={(event) => {
            event.stopPropagation();
            setState('');
            refresh((v) => v + 1);
          }}
        >
          <RefreshCw />
          刷新
        </Button>
      </div>
      <section className="flex items-center gap-3 rounded-2xl border p-4">
        <span className="grid size-10 place-items-center rounded-xl bg-muted">
          <Globe className="size-5" />
        </span>
        <div className="min-w-0 flex-1">
          <b>Atd 浏览器助手</b>
          <p className="text-xs text-muted-foreground">Chrome / Edge · 所有 Bot 可用</p>
        </div>
        <output
          className={
            state === '已连接'
              ? 'text-xs font-medium text-emerald-700'
              : 'max-w-1/2 text-xs text-muted-foreground'
          }
        >
          {state === '已连接' ? '● 已连接' : state || '正在检查连接…'}
        </output>
      </section>
      <h3 className="mt-3 text-sm font-semibold">安装与管理</h3>
      <details className="group rounded-2xl border">
        <summary className="flex cursor-pointer list-none items-center gap-3 p-4">
          <span className="grid size-10 place-items-center rounded-xl bg-muted">
            <Puzzle className="size-5" />
          </span>
          <div className="flex-1">
            <b>安装扩展</b>
            <p className="text-xs text-muted-foreground">适用于 Chrome 和 Edge</p>
          </div>
          <span className="text-xs group-open:hidden">查看步骤</span>
          <span className="hidden text-xs group-open:inline">收起</span>
          <ChevronDown className="size-4 group-open:rotate-180" />
        </summary>
        <div className="grid justify-items-start gap-3 border-t p-4">
          <p className="text-sm leading-6 text-muted-foreground">
            打开 chrome://extensions 或
            edge://extensions，启用开发者模式，选择「加载已解压的扩展程序」，再选择助手目录。升级后请重新加载扩展。
          </p>
          <Button type="button" size="sm" variant="outline" onClick={() => post('extensionFolder')}>
            <FolderOpen />
            打开扩展目录
          </Button>
        </div>
      </details>
      <p className="text-xs text-muted-foreground">如需停止访问，请在浏览器中停用扩展。</p>
    </>
  );
}
