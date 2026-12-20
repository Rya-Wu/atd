import { endpoint } from './endpoint';
import { ArrowLeft, Check } from 'lucide-react';
import { useState } from 'react';
import { Question } from './question';
import { Connections, Capabilities, ContextLimit } from './gateway-controls';
import { Button } from './hint-button';
import { ScrollArea } from '@atd/ui/components/scroll-area';
import { Input } from '@atd/ui/components/input';
import { Spinner } from '@atd/ui/components/spinner';

export function Gateway({ data, configure, busy, request, fieldClass }) {
  const profiles = Object.fromEntries(
    Object.entries(data.profiles || {}).filter(([, p]) => p.model),
  );
  const hasProfiles = Object.keys(profiles).length > 0;
  const [overview, setOverview] = useState(hasProfiles);
  const initial = data.selected || 'default';
  const [editing, setEditing] = useState(initial);
  const [question, ask] = useState(null);
  const original = data.profiles?.[editing] || {};
  const [profile, setProfile] = useState(original),
    [alias, rename] = useState(initial),
    [key, secret] = useState(''),
    [keyOrigin, bindKey] = useState(''),
    [cleared, markCleared] = useState(false),
    [touched, touchName] = useState(false),
    [probe, setProbe] = useState('idle');
  const [models, setModels] = useState([]),
    [search, filter] = useState('');
  const address = endpoint(profile.base_url || '');
  const name = alias.trim(),
    model = profile.model?.trim();
  const duplicate = name !== editing && Object.hasOwn(profiles, name);
  const canFetch = !busy && address && name && !duplicate;
  const ready = canFetch && model;
  const checking = busy && probe === 'checking';
  const verified = !!probe?.chat;
  const sameTarget =
    name === editing && address && endpoint(original.base_url || '')?.base === address.base;
  const saved = Object.hasOwn(profiles, editing);
  function choose(next) {
    if (busy) return;
    const change = () => {
      setOverview(next === null);
      next ??= initial;
      setEditing(next);
      rename(next);
      secret('');
      bindKey('');
      markCleared(false);
      touchName(false);
      resetCatalog();
      update(profiles[next] || {});
    };
    if (
      !overview &&
      (key || editing !== alias || JSON.stringify(original) !== JSON.stringify(profile))
    ) {
      ask({
        title: '放弃尚未保存的修改？',
        text: '切换后，当前表单的修改和输入的密钥将被清除。',
        action: '放弃修改',
        answer: (confirmed) => {
          if (confirmed) change();
        },
      });
    } else change();
  }
  function remove() {
    if (!saved || busy) return;
    const remaining = { ...profiles };
    delete remaining[editing];
    const selected = editing === data.selected ? Object.keys(remaining)[0] || '' : data.selected;
    const next = remaining[selected];
    ask({
      title: '删除连接？',
      text:
        '将移除「' +
        editing +
        '」及其密钥，历史对话仍可查看。' +
        (next ? '删除后使用「' + selected + '」 · ' + next.base_url : '删除后需要重新设置模型。'),
      action: '删除连接',
      answer: (yes) => {
        if (yes)
          configure({
            selected,
            profiles: remaining,
            local_only: endpoint(next?.base_url || '')?.local ?? true,
          });
      },
    });
  }
  function update(next) {
    setProbe('idle');
    setProfile(next);
  }
  function resetCatalog() {
    setModels([]);
    filter('');
  }
  function draft() {
    const selected = {
      ...profile,
      model: model || '',
      base_url: sameTarget ? original.base_url : address.base,
      allow_public: sameTarget ? (original.allow_public ?? !address.local) : !address.local,
    };
    return {
      ...data,
      selected: name,
      local_only: address.local,
      profiles: { ...profiles, [name]: selected },
    };
  }
  function discover() {
    if (!canFetch) return;
    if (!verified) setProbe('idle');
    resetCatalog();
    request('models', JSON.stringify(draft()), { key: key.trim() || undefined }, (ids) => {
      setModels(ids);
      if (ids.length === 1 && !model) update({ ...profile, model: ids[0] });
    });
  }
  function detect(save = false) {
    if (!ready) return;
    setProbe('checking');
    request('probe', JSON.stringify(draft()), { key: key.trim() || undefined }, (result) => {
      setProbe(result.chat ? result : 'idle');
      if (save && result.chat) configure(draft(), key.trim() || undefined);
    });
  }
  const matches = models.filter((id) => id.toLowerCase().includes(search.trim().toLowerCase()));
  return (
    <>
      <Question question={question} close={() => ask(null)} />
      {overview ? (
        <Connections {...{ profiles, choose, busy }} selected={data.selected} />
      ) : (
        <>
          <header className="flex min-w-0 items-center gap-2">
            {hasProfiles && (
              <Button size="sm" variant="ghost" disabled={busy} onClick={() => choose(null)}>
                <ArrowLeft />
                模型连接
              </Button>
            )}
            <h2 className="truncate text-sm font-semibold">{saved ? editing : '添加连接'}</h2>
            {saved && editing === data.selected && (
              <span className="ml-auto shrink-0 text-xs text-status-green">使用中</span>
            )}
          </header>
          <fieldset disabled={busy} className="grid min-w-0 gap-4 text-sm">
            <section className="grid min-w-0 gap-3 rounded-2xl border p-4">
              <h3 className="font-semibold">连接信息</h3>
              <label htmlFor="gateway-name" className="grid min-w-0 gap-1">
                连接名称
                <Input
                  id="gateway-name"
                  className={fieldClass}
                  value={alias}
                  onBlur={() => touchName(true)}
                  onChange={(e) => {
                    setProbe('idle');
                    resetCatalog();
                    rename(e.target.value);
                  }}
                />
              </label>
              {touched && !name && <output className="text-destructive">请填写连接名称。</output>}
              {duplicate && (
                <p role="alert" className="text-destructive">
                  已有同名连接，请换个名称或从上方选择该连接。
                </p>
              )}
              <label htmlFor="gateway-url" className="grid min-w-0 gap-1">
                网关地址
                <Input
                  id="gateway-url"
                  className={fieldClass}
                  value={profile.base_url || ''}
                  placeholder="https://"
                  onBlur={() => {
                    if (key && address && !keyOrigin) bindKey(address.origin);
                  }}
                  onChange={(e) => {
                    resetCatalog();
                    const next = endpoint(e.target.value);
                    if (key && keyOrigin && next && next.origin !== keyOrigin) {
                      secret('');
                      bindKey('');
                      markCleared(true);
                    }
                    update({ ...profile, base_url: e.target.value });
                  }}
                />
              </label>
              {!address && profile.base_url && (
                <output className="text-sm text-destructive">
                  请填写完整的 HTTPS 地址。回环地址也支持 HTTP。
                </output>
              )}
              <label htmlFor="gateway-key" className="grid min-w-0 gap-1">
                API 密钥
                <Input
                  id="gateway-key"
                  className={fieldClass}
                  type="password"
                  value={key}
                  autoComplete="off"
                  placeholder={saved && sameTarget ? '留空保留原密钥' : '按需填写'}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' && !e.nativeEvent.isComposing) discover();
                  }}
                  onChange={(e) => {
                    setProbe('idle');
                    resetCatalog();
                    secret(e.target.value);
                    markCleared(false);
                    bindKey(e.target.value ? address?.origin || keyOrigin : '');
                  }}
                />
              </label>
              {cleared && (
                <output className="leading-5 text-status-amber">
                  网关已变更，已清空输入的密钥。
                </output>
              )}
              {!cleared && saved && name === editing && address && !sameTarget && !key && (
                <output className="leading-5 text-muted-foreground">新地址不会沿用原密钥。</output>
              )}
            </section>
            <section className="grid min-w-0 gap-3 rounded-2xl border p-4">
              <h3 className="font-semibold">模型选择</h3>
              <div className="flex items-end gap-2">
                <label htmlFor="gateway-model" className="grid min-w-0 flex-1 gap-1">
                  对话模型 ID
                  <Input
                    id="gateway-model"
                    className={fieldClass}
                    value={profile.model || ''}
                    onChange={(e) => update({ ...profile, model: e.target.value })}
                  />
                </label>
                <Button variant="outline" disabled={!canFetch} onClick={discover}>
                  {models.length ? '刷新模型' : '获取模型'}
                </Button>
              </div>
              {models.length > 0 && (
                <div className="grid min-w-0 gap-1 rounded-xl border p-1">
                  {models.length > 6 && (
                    <Input
                      className={fieldClass}
                      aria-label="搜索模型"
                      placeholder="搜索模型"
                      value={search}
                      onChange={(e) => filter(e.target.value)}
                    />
                  )}
                  <ScrollArea className="h-28 min-w-0">
                    {matches.map((id) => (
                      <Button
                        key={id}
                        variant={model === id ? 'secondary' : 'ghost'}
                        className="w-full justify-start"
                        onClick={() => {
                          update({ ...profile, model: id });
                          resetCatalog();
                        }}
                      >
                        <span className="truncate" title={id}>
                          {id}
                        </span>
                      </Button>
                    ))}
                    {!matches.length && (
                      <p className="p-2 text-sm text-muted-foreground">没有匹配的模型</p>
                    )}
                  </ScrollArea>
                </div>
              )}
              <label htmlFor="gateway-image-model" className="grid gap-1">
                生图模型 ID（可选）
                <Input
                  id="gateway-image-model"
                  className={fieldClass}
                  value={profile.image_model || ''}
                  onChange={(e) => update({ ...profile, image_model: e.target.value })}
                  placeholder="留空时使用当前对话模型"
                />
                <small className="text-xs text-muted-foreground">
                  填写后使用同一网关的 /images/generations。留空时 GPT Image 和 DALL·E
                  直接生图，其他模型需能在对话中返回内嵌图片。
                </small>
              </label>
              <ContextLimit
                value={
                  verified
                    ? probe.context_limit
                    : sameTarget && model === original.model && !key
                      ? data.connections?.[editing]?.detected_limit
                      : null
                }
                verified={verified}
              />
            </section>
          </fieldset>
          <div className="sticky bottom-0 flex flex-wrap items-center justify-end gap-2 border-t bg-background py-3">
            {saved && name === editing && (
              <Button
                variant="ghost"
                size="sm"
                className="mr-auto px-1 text-destructive"
                disabled={busy}
                onClick={remove}
              >
                删除连接
              </Button>
            )}
            {verified && <Capabilities result={probe} />}
            <div className="flex items-center gap-2">
              <Button
                variant="outline"
                className="min-w-16"
                disabled={!ready}
                onClick={() => detect()}
                aria-busy={checking}
                aria-description="仅发送测试文本、图片和工具请求，不发送聊天记录。"
                aria-label={verified ? '检测成功，重新检测' : checking ? '正在检测' : '检测'}
                title={verified ? '检测成功，点击重新检测' : undefined}
              >
                {checking ? (
                  <Spinner />
                ) : verified ? (
                  <Check aria-hidden strokeWidth={3} className="size-5 text-status-green" />
                ) : (
                  '检测'
                )}
              </Button>
              <output className="sr-only">
                {verified ? '检测成功' : checking ? '正在检测' : ''}
              </output>
              <Button
                disabled={!ready}
                onClick={() => {
                  if (!verified && probe !== 'checking') return detect(true);
                  configure(draft(), key.trim() || undefined);
                }}
              >
                {probe === 'checking' && !busy
                  ? '仅保存连接'
                  : saved && name && name !== editing
                    ? '另存并启用'
                    : name && data.selected && name !== data.selected
                      ? '保存并启用'
                      : '保存连接'}
              </Button>
            </div>
          </div>
        </>
      )}
    </>
  );
}
