import { useState } from 'react';
import { Button } from './hint-button';
import { Input } from '@atd/ui/components/input';
import { Textarea } from '@atd/ui/components/textarea';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@atd/ui/components/select';

function validUrl(raw) {
  try {
    const url = new URL(raw);
    return (
      ['http:', 'https:'].includes(url.protocol) &&
      !url.username &&
      !url.password &&
      !url.search &&
      !url.hash
    );
  } catch {
    return false;
  }
}

function record(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function pastedServer(text) {
  let server = JSON.parse(text);
  if (!record(server)) throw Error();
  let name = server.name;
  if ('mcpServers' in server) {
    if (!record(server.mcpServers)) throw Error();
    const entries = Object.entries(server.mcpServers);
    if (entries.length !== 1) throw Error();
    [name, server] = entries[0];
  }
  if (
    !record(server) ||
    (name !== undefined && typeof name !== 'string') ||
    ('type' in server && server.type !== 'stdio') ||
    ('transport' in server && server.transport !== 'stdio') ||
    'url' in server ||
    typeof server.command !== 'string' ||
    !server.command.trim() ||
    /[\r\n\0]/.test(server.command) ||
    ('cwd' in server && (typeof server.cwd !== 'string' || /[\r\n\0]/.test(server.cwd)))
  )
    throw Error();
  return {
    ...(name !== undefined && { name }),
    command: server.command,
    args: JSON.stringify(server.args) ?? '',
    cwd: server.cwd ?? '',
    env: JSON.stringify(server.env) ?? '',
    importError: '',
  };
}

function parse(text, fallback) {
  if (!text.trim()) return fallback;
  try {
    return JSON.parse(text);
  } catch {
    // Never include parser excerpts in diagnostics. The input may hold secrets.
    return null;
  }
}

function stdioOptions(draft) {
  if (draft.importError) return { error: { field: 'command', message: draft.importError } };
  const args = parse(draft.args, []);
  if (!Array.isArray(args) || args.some((v) => typeof v !== 'string' || v.includes('\0'))) {
    return {
      error: { field: 'args', message: '请将参数写成 JSON 字符串数组，每个参数单独一项。' },
    };
  }
  const env = parse(draft.env, {});
  if (
    !record(env) ||
    Object.entries(env).some(
      ([key, value]) =>
        !key.trim() || /[=\0]/.test(key) || typeof value !== 'string' || value.includes('\0'),
    )
  ) {
    return {
      error: {
        field: 'env',
        message: '请使用 JSON 对象填写环境变量，变量名和变量值都要使用字符串。',
      },
    };
  }
  const command = draft.command.trim();
  const cwd = draft.cwd.trim();
  if (!command) return {};
  return {
    options: {
      transport: 'stdio',
      command,
      args,
      ...(cwd && { cwd }),
      ...(Object.keys(env).length > 0 && { env }),
    },
  };
}

function confirmLaunch({ command, args, cwd, env }, launch) {
  return {
    title: '启动本地 MCP 服务？',
    text: [
      '此程序将以你的 Windows 用户权限运行，可以访问文件和网络。请核对命令和参数。',
      '启动命令\n' + command,
      args.length > 0 && '参数\n' + JSON.stringify(args),
      cwd && '工作目录\n' + cwd,
      env && '环境变量名\n' + Object.keys(env).join('、'),
    ]
      .filter(Boolean)
      .join('\n\n'),
    action: '启动并检测',
    answer: (ok) => {
      if (ok) launch();
    },
  };
}

function StdioFields({ draft, change, error }) {
  function paste(event) {
    const text = event.clipboardData.getData('text/plain').trim();
    if (!text.startsWith('{')) return;
    event.preventDefault();
    try {
      change(pastedServer(text));
    } catch {
      change({
        command: '',
        importError: '请粘贴一个含 command 的 stdio 服务配置，mcpServers 中仅保留一个服务。',
      });
    }
  }
  function input(key) {
    const invalid = error?.field === key;
    return {
      id: 'mcp-' + key,
      value: draft[key],
      autoComplete: 'off',
      spellCheck: false,
      'aria-invalid': invalid,
      'aria-describedby': invalid ? 'mcp-field-error' : undefined,
      onChange: (e) => change({ [key]: e.target.value, importError: '' }),
    };
  }
  return (
    <>
      <label htmlFor="mcp-command" className="grid min-w-0 gap-1 text-xs font-medium">
        启动命令
        <Input {...input('command')} onPaste={paste} placeholder="例如 npx、uvx 或程序的绝对路径" />
        <span className="font-normal text-muted-foreground">
          也可以在此粘贴单个服务的 JSON 配置，支持 mcpServers。
        </span>
      </label>
      <label htmlFor="mcp-args" className="grid min-w-0 gap-1 text-xs font-medium">
        参数（可选，JSON 数组）
        <Textarea
          {...input('args')}
          className="max-h-36 min-w-0 font-mono font-normal"
          placeholder={'["-y", "@modelcontextprotocol/server-everything"]'}
        />
      </label>
      <label htmlFor="mcp-cwd" className="grid min-w-0 gap-1 text-xs font-medium">
        工作目录（可选）
        <Input {...input('cwd')} placeholder="本机文件夹的绝对路径" />
      </label>
      <label htmlFor="mcp-env" className="grid min-w-0 gap-1 text-xs font-medium">
        环境变量（可选，JSON 对象）
        <Textarea
          {...input('env')}
          className="max-h-36 min-w-0 font-mono font-normal"
          placeholder={'{"LOG_LEVEL": "info"}'}
        />
        <span className="font-normal text-muted-foreground">
          环境变量值在本机加密保存。请勿将密钥写入启动命令或参数。
        </span>
      </label>
      {error && (
        <p role="alert" id="mcp-field-error" className="text-xs text-destructive">
          {error.message}
        </p>
      )}
    </>
  );
}

export function Tools({ tools }) {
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

export function McpConnection({ busy, servers, allowStdio, ask, command, cancel }) {
  const [draft, edit] = useState({
    name: '',
    transport: 'http',
    url: '',
    command: '',
    args: '',
    cwd: '',
    env: '',
  });
  function change(fields) {
    edit({ ...draft, ...fields, tools: null });
  }
  const name = draft.name.trim();
  const url = draft.url.trim();
  const duplicate = servers?.some((s) => s.name === name);
  const local = draft.transport === 'stdio';
  const stdio = local && stdioOptions(draft);
  const invalid = !local && url && !validUrl(url);
  const invalidName =
    name && (/[·\p{Cc}]/u.test(name) || new TextEncoder().encode(name).length > 100);
  const ready =
    servers &&
    name &&
    !invalidName &&
    !duplicate &&
    (local ? allowStdio && stdio.options : url && !invalid);
  function submit(save) {
    if (!ready) return;
    const params = local ? { name, ...stdio.options } : { name, url };
    function probe() {
      const checking = { ...draft, tools: null };
      edit(checking);
      command('probe', params, ({ tools }) => {
        // A late response must never authorize a different command.
        edit((current) => (current === checking ? { ...checking, tools } : current));
      });
    }
    if (save && draft.tools) command('save', { ...params, tools: draft.tools });
    else if (local) ask(confirmLaunch(params, probe));
    else probe();
  }
  return (
    <fieldset disabled={busy} className="grid min-w-0 gap-3 rounded-2xl border p-4">
      <div className="grid min-w-0 gap-1 text-xs font-medium">
        连接类型
        <Select
          disabled={busy}
          value={draft.transport}
          onValueChange={(transport) => change({ transport })}
        >
          <SelectTrigger aria-label="连接类型" className="w-full font-normal">
            <SelectValue />
          </SelectTrigger>
          <SelectContent className="bg-background">
            <SelectItem value="http">远程 HTTP / HTTPS</SelectItem>
            <SelectItem value="stdio" disabled={!allowStdio}>
              本地 stdio
            </SelectItem>
          </SelectContent>
        </Select>
      </div>
      <label htmlFor="mcp-name" className="grid min-w-0 gap-1 text-xs font-medium">
        服务名称
        <Input
          id="mcp-name"
          value={draft.name}
          placeholder="例如，项目文档"
          onChange={(e) => change({ name: e.target.value })}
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
      {local ? (
        <StdioFields draft={draft} change={change} error={stdio.error} />
      ) : (
        <label htmlFor="mcp-url" className="grid min-w-0 gap-1 text-xs font-medium">
          服务地址
          <Input
            id="mcp-url"
            value={draft.url}
            autoComplete="off"
            placeholder="https://example.com/mcp"
            onChange={(e) => change({ url: e.target.value })}
          />
        </label>
      )}
      {invalid && (
        <p role="alert" className="text-xs text-destructive">
          请使用 HTTP 或 HTTPS 地址，不要包含凭据、查询参数或片段。
        </p>
      )}
      {draft.tools && (
        <>
          <output className="text-xs">发现 {draft.tools.length} 个工具</output>
          <Tools tools={draft.tools} />
        </>
      )}
      {local && (
        <p className="text-xs text-muted-foreground">
          {draft.tools
            ? '保存时会再次启动程序，核对工具列表。'
            : '检测会在本机运行命令，请只添加你信任的服务。'}
        </p>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <Button
          disabled={!ready || draft.tools?.length === 0}
          onClick={() => submit(!!draft.tools)}
        >
          {draft.tools ? '保存连接' : '检测连接'}
        </Button>
        {draft.tools && (
          <Button variant="outline" disabled={!ready} onClick={() => submit(false)}>
            重新检测
          </Button>
        )}
        <Button variant="ghost" onClick={cancel}>
          取消
        </Button>
      </div>
    </fieldset>
  );
}
