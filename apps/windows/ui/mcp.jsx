import { Question } from './question';
import { query } from './bridge';
import { useState, useEffect } from 'react';
import { Button } from './hint-button';
import { Switch } from '@atd/ui/components/switch';
import { Plug, Plus, RotateCw, ChevronDown } from 'lucide-react';
import { McpConnection, Tools } from './mcp-connection';

export function McpSettings({ busy, manage, grants }) {
  const [catalog, setCatalog] = useState(null);
  const servers = catalog?.servers;
  const allowStdio = catalog?.allowStdio !== false;
  const [adding, add] = useState(false);
  function command(op, params, done) {
    manage('mcp ' + op + ' ' + JSON.stringify(params), (result) => {
      setCatalog(result);
      if (op === 'save') add(false);
      done?.(result.preview);
    });
  }
  const [expanded, expand] = useState(null);
  const [question, ask] = useState(null);
  const [version, refresh] = useState(0);
  const [issue, report] = useState('');
  useEffect(
    () =>
      query('mcpList', '', ({ info, error }) => {
        if (error || !info) return report(error || '无法读取服务列表');
        try {
          const list = JSON.parse(info);
          if (!Array.isArray(list.servers)) throw Error();
          setCatalog(list);
          report('');
        } catch {
          report('服务列表不可用，请重试');
        }
      }),
    [version, grants],
  );
  const loading = !servers && !issue;
  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <Question question={question} close={() => ask(null)} />
        <div className="mr-auto">
          <h2 className="text-xl font-semibold">MCP 服务</h2>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          title="刷新服务"
          aria-label="刷新服务"
          disabled={busy || loading}
          onClick={() => {
            setCatalog(null);
            report('');
            refresh((v) => v + 1);
          }}
        >
          <RotateCw />
        </Button>
        <Button size="sm" disabled={busy || !servers || adding} onClick={() => add(true)}>
          <Plus />
          添加连接
        </Button>
      </div>
      {!allowStdio && (
        <p className="text-xs text-muted-foreground">当前设备策略仅允许管理员配置本地服务。</p>
      )}
      {adding && (
        <McpConnection {...{ busy, servers, allowStdio, ask, command }} cancel={() => add(false)} />
      )}
      {loading && <output className="text-sm text-muted-foreground">正在读取服务列表…</output>}
      {issue && (
        <p role="alert" className="text-sm text-destructive">
          {issue}
        </p>
      )}
      {servers?.length === 0 && (
        <p className="py-4 text-center text-sm text-muted-foreground">尚未添加服务</p>
      )}
      {!!servers?.length && (
        <h3 className="mt-3 text-sm font-semibold">服务列表 · {servers.length}</h3>
      )}
      <div className="divide-y overflow-hidden rounded-2xl border empty:hidden">
        {servers?.map((s) => (
          <div key={s.name}>
            <div className="flex items-center gap-3 p-4">
              <button
                type="button"
                className="flex min-w-0 flex-1 items-center gap-3 text-left"
                aria-expanded={expanded === s.name}
                onClick={() => expand(expanded === s.name ? null : s.name)}
              >
                <span className="grid size-10 shrink-0 place-items-center rounded-xl bg-muted">
                  <Plug className="size-5" />
                </span>
                <span className="grid min-w-0 flex-1 gap-1">
                  <b className="truncate" title={s.name}>
                    {s.name}
                  </b>
                  <small className="truncate text-xs text-muted-foreground" title={s.url}>
                    {s.kind === 'stdio' ? (s.managed ? '受管 stdio' : '本地 stdio') : s.url}
                  </small>
                </span>
              </button>
              <Switch
                disabled={busy || (s.kind === 'stdio' && !s.managed && !allowStdio)}
                aria-label={s.name}
                checked={s.enabled}
                onCheckedChange={(enabled) => command('toggle', { name: s.name, enabled })}
              />
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label={'查看工具 ' + s.name}
                aria-expanded={expanded === s.name}
                onClick={() => expand(expanded === s.name ? null : s.name)}
              >
                <ChevronDown className={expanded === s.name ? 'rotate-180' : ''} />
              </Button>
            </div>
            {expanded === s.name && (
              <div className="grid gap-3 border-t bg-muted/30 p-4">
                <Tools tools={s.tools} />
                {!s.managed && (
                  <Button
                    disabled={busy}
                    className="justify-self-start"
                    variant="outline"
                    size="sm"
                    onClick={() =>
                      ask({
                        title: '移除 MCP 服务？',
                        text: s.name,
                        action: '移除',
                        answer: (ok) => {
                          if (ok) command('remove', { name: s.name });
                        },
                      })
                    }
                  >
                    移除
                  </Button>
                )}
              </div>
            )}
          </div>
        ))}
      </div>
    </>
  );
}
