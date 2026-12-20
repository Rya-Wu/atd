import { Question } from './question';
import { query } from './bridge';
import { useState, useEffect } from 'react';
import { Button } from '@atd/ui/components/button';
import { Input } from '@atd/ui/components/input';
import { Switch } from '@atd/ui/components/switch';
import { Plug, Plus, RotateCw, ChevronDown } from 'lucide-react';

function validUrl(raw) {
  try {
    const url = new URL(raw);
    return url.protocol === 'https:' && !url.username && !url.password && !url.search && !url.hash;
  } catch {
    return false;
  }
}
function Tools({ tools }) {
  return (
    <ul className="flex flex-wrap gap-1">
      {tools.map((name) => (
        <li key={name} className="max-w-full rounded-lg bg-muted px-2 py-1 text-xs wrap-anywhere">
          {name}
        </li>
      ))}
    </ul>
  );
}
export function McpSettings({ busy, manage, grants }) {
  const [servers, setServers] = useState(null);
  const [preview, test] = useState(null);
  const [draft, edit] = useState(null);
  function command(op, params) {
    manage('mcp ' + op + (params ? ' ' + JSON.stringify(params) : ''), (result) => {
      setServers(result.servers);
      test(result.preview);
      if (op === 'save') edit(null);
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
          const list = JSON.parse(info).servers;
          if (!Array.isArray(list)) throw Error();
          setServers(list);
          report('');
        } catch {
          report('服务列表不可用，请重试');
        }
      }),
    [version, grants],
  );
  const loading = !servers && !issue;
  const name = draft?.name.trim();
  const url = draft?.url.trim();
  const duplicate = servers?.some((s) => s.name === name);
  const invalid = url && !validUrl(url);
  const invalidName =
    name && (/[·\p{Cc}]/u.test(name) || new TextEncoder().encode(name).length > 100);
  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <Question question={question} close={() => ask(null)} />
        <div className="mr-auto">
          <h2 className="text-xl font-semibold">MCP 服务</h2>
          <p className="mt-1 text-sm text-muted-foreground">管理工具服务和连接状态。</p>
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          title="刷新服务"
          aria-label="刷新服务"
          disabled={busy || loading}
          onClick={() => {
            setServers(null);
            report('');
            refresh((v) => v + 1);
          }}
        >
          <RotateCw />
        </Button>
        <Button
          size="sm"
          disabled={busy || !servers || !!draft}
          onClick={() => edit({ name: '', url: '' })}
        >
          <Plus />
          添加连接
        </Button>
      </div>
      {draft && (
        <fieldset disabled={busy} className="grid min-w-0 gap-3 rounded-2xl border p-4">
          <label htmlFor="mcp-name" className="grid gap-1 text-xs font-medium">
            服务名称
            <Input
              id="mcp-name"
              value={draft.name}
              placeholder="例如，项目文档"
              onChange={(e) => {
                test(null);
                edit({ ...draft, name: e.target.value });
              }}
            />
          </label>
          {duplicate && (
            <p role="alert" className="text-xs text-destructive">
              名称已使用
            </p>
          )}
          {invalidName && (
            <p role="alert" className="text-xs text-destructive">
              服务名称最多 100 字节，不能含控制字符或「·」。
            </p>
          )}
          <label htmlFor="mcp-url" className="grid gap-1 text-xs font-medium">
            服务地址
            <Input
              id="mcp-url"
              value={draft.url}
              autoComplete="off"
              placeholder="https://example.com/mcp"
              onChange={(e) => {
                test(null);
                edit({ ...draft, url: e.target.value });
              }}
            />
          </label>
          {invalid && (
            <p role="alert" className="text-xs text-destructive">
              请使用 HTTPS 地址，不要包含凭据、查询参数或片段。
            </p>
          )}
          {preview && (
            <>
              <output className="text-xs">发现 {preview.tools.length} 个工具</output>
              <Tools tools={preview.tools} />
            </>
          )}
          <div className="flex items-center gap-2">
            {preview ? (
              <Button
                disabled={!preview.tools.length}
                onClick={() => command('save', { name, url, tools: preview.tools })}
              >
                保存连接
              </Button>
            ) : (
              <Button
                disabled={!name || invalidName || !url || invalid || duplicate}
                onClick={() => command('probe', { name, url })}
              >
                检测连接
              </Button>
            )}
            <Button
              variant="ghost"
              onClick={() => {
                edit(null);
                test(null);
              }}
            >
              取消
            </Button>
          </div>
        </fieldset>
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
                  <b className="truncate">{s.name}</b>
                  <small className="truncate text-xs text-muted-foreground">
                    {s.kind === 'stdio' ? '受管 stdio' : s.url}
                  </small>
                </span>
              </button>
              <Switch
                disabled={busy}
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
                {s.kind === 'http' && (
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
