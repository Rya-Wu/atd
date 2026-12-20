import { useState } from 'react';
import { Dialog, DialogContent, DialogTitle } from '@atd/ui/components/dialog';
import { Input } from '@atd/ui/components/input';
import { Textarea } from '@atd/ui/components/textarea';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Button } from './hint-button';
import { Rules, Choice } from './flow-rules';
import { labels } from './flow-layout';
import { kinds, exclusive } from './flow-model';

function validate(n, f, bots) {
  if (!n.name.trim()) return '请填写名称';
  if (n.type === 'start' && (!f.name.trim() || !/^[a-z一-龥][a-z0-9一-龥_-]{0,23}$/.test(f.cmd)))
    return '请填写协作名称与有效指令';
  if (n.type === 'bot' && !bots.some((b) => b.id === n.bot)) return '请选择可用的 Bot';
  if (n.send) {
    if (f.edges.some(([a, b]) => b === n.id && !exclusive(f, a, b)))
      return '每次外发需要独立的审批节点';
    if (!/^oc_[a-zA-Z0-9_-]+$/.test(n.job)) return '群 ID 应以 oc_ 开头';
    if (
      f.edges.some(
        ([a, b, p]) =>
          b === n.id && (p !== 0 || f.nodes.find((x) => x.id === a).type !== 'approve'),
      )
    )
      return '外发只能连接审批的允许出口，请先断开其他输入';
  }
  if (!n.job.trim()) return '请填写节点说明';
  if (n.type === 'if') {
    const names = labels(n).map((s) => s.trim());
    if (names.includes('') || new Set(names).size !== names.length) return '分支名称不能为空或重复';
    if (
      n.rules.some((r) => r.tests.some((t) => !['为空', '非空'].includes(t.op) && !t.value.trim()))
    )
      return '请补全条件的比较值';
  }
}

export function FlowNode({ flow, id, bots, close, apply }) {
  const [draft, setDraft] = useState(flow);
  const n = draft.nodes.find((x) => x.id === id);
  const update = (fn) => {
    const f = structuredClone(draft);
    fn(
      f.nodes.find((x) => x.id === id),
      f,
    );
    setDraft(f);
  };
  const problem = validate(n, draft, bots);
  const start = n.type === 'start';
  function remove() {
    apply({
      ...flow,
      nodes: flow.nodes.filter((x) => x.id !== id),
      edges: flow.edges.filter(([a, b]) => a !== id && b !== id),
    });
  }
  return (
    <Dialog
      open
      onOpenChange={(v) => {
        if (!v) close();
      }}
    >
      <DialogContent
        className={n.type === 'if' ? 'flex max-w-2xl flex-col gap-4' : 'flex flex-col gap-4'}
      >
        <DialogTitle>
          {start ? '协作指令' : n.type === 'if' ? '分支规则' : kinds[n.type] + ' · #' + id}
        </DialogTitle>
        <ScrollArea className="min-h-0">
          <div className="grid min-w-0 gap-3 p-1">
            {start ? (
              <>
                <label htmlFor="flow-title">
                  协作名称
                  <Input
                    id="flow-title"
                    value={draft.name}
                    maxLength={30}
                    onChange={(e) => update((d, f) => (f.name = e.target.value))}
                  />
                </label>
                <label htmlFor="flow-command">
                  会话指令
                  <Input
                    id="flow-command"
                    value={'/' + draft.cmd}
                    maxLength={25}
                    onChange={(e) =>
                      update((d, f) => {
                        f.cmd = e.target.value.replace('/', '');
                        d.job = '/' + f.cmd;
                      })
                    }
                  />
                </label>
                <p className="text-xs text-muted-foreground">
                  中文或小写字母开头，可包含数字、下划线和短横线，最多 24 个字符。
                </p>
              </>
            ) : n.type === 'if' ? (
              <Rules flow={draft} node={n} update={update} />
            ) : (
              <>
                {n.type === 'bot' && (
                  <>
                    <Choice
                      label="指定 Bot"
                      value={n.bot}
                      options={{
                        '': '选择 Bot',
                        ...Object.fromEntries(bots.map((b) => [b.id, b.name])),
                      }}
                      onChange={(v) =>
                        update((d) => {
                          d.bot = v;
                          d.name = bots.find((b) => b.id === v)?.name || 'Bot';
                        })
                      }
                    />
                    {!bots.length && (
                      <p className="text-sm text-destructive">请先在 Bot 设置中新建 Bot。</p>
                    )}
                    <Choice
                      label="环境来源"
                      value={n.source || ''}
                      options={{
                        '': '仅使用会话与上游结果',
                        git: '读取已授权 Git 仓库',
                        feishu: '读取已授权飞书群',
                      }}
                      onChange={(v) => update((d) => (d.source = v))}
                    />
                    {n.source && (
                      <p className="text-xs text-muted-foreground">
                        仅访问已授权配置中的范围。缺少授权时不会自动扩大权限。
                      </p>
                    )}
                  </>
                )}
                <label htmlFor="flow-name">
                  节点名称
                  <Input
                    id="flow-name"
                    value={n.name}
                    maxLength={30}
                    onChange={(e) => update((d) => (d.name = e.target.value))}
                  />
                </label>
                {n.type === 'end' && (
                  <Choice
                    label="交付方式"
                    options={{ local: '在当前会话展示', send: '审批后发送至飞书群' }}
                    value={n.send ? 'send' : 'local'}
                    onChange={(v) =>
                      update((d) => {
                        d.send = v === 'send';
                        d.job = d.send ? '' : '在当前会话展示';
                      })
                    }
                  />
                )}
                <label htmlFor="flow-job">
                  {n.send ? '飞书群 ID' : n.type === 'bot' ? '本步职责' : '节点说明'}
                  <Textarea
                    id="flow-job"
                    value={n.job}
                    placeholder={n.send ? 'oc_…' : '填写说明'}
                    maxLength={n.send ? 100 : 1024}
                    onChange={(e) => update((d) => (d.job = e.target.value))}
                  />
                </label>
                {n.send && (
                  <p className="text-xs text-muted-foreground">
                    请直接连接审批节点的「允许」出口。每次发送前确认群和正文。
                  </p>
                )}
              </>
            )}
          </div>
        </ScrollArea>
        <div className="flex flex-wrap items-center gap-2">
          {!start && (
            <Button variant="ghost" className="text-destructive" onClick={remove}>
              删除节点
            </Button>
          )}
          <output className="flex-1 text-xs text-destructive">{problem}</output>
          <Button variant="outline" onClick={close}>
            取消
          </Button>
          <Button disabled={Boolean(problem)} onClick={() => apply(draft)}>
            应用
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
