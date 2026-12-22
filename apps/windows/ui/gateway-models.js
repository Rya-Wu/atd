import { endpoint } from './endpoint';

export function gatewayGroups(data) {
  const groups = new Map();
  for (const [key, p] of Object.entries(data.profiles || {})) {
    if (!p.model) continue;
    const name = p.gateway || key;
    if (!groups.has(name))
      groups.set(name, { name, url: p.base_url, key: '', models: [], preferred: p.image_model });
    const g = groups.get(name);
    const f = data.connections?.[key];
    g.models.push({
      key,
      id: p.model,
      limit: p.context_limit ?? 8192,
      art:
        p.can_generate ??
        (p.image_model === p.model || /(^|\/)(gpt-image-|dall-e-[23]$)/.test(p.model)),
      features: p.capabilities ??
        f?.features ?? { tools: !!f?.tools, vision: !!f?.vision, stream: !!f?.stream },
    });
  }
  for (const g of groups.values()) {
    g.models.sort(
      (a, b) => (data.profiles[a.key].model_order ?? 0) - (data.profiles[b.key].model_order ?? 0),
    );
    if (g.preferred && !g.models.some((m) => m.id === g.preferred))
      g.models.push({ ...newModel(), id: g.preferred, art: true });
  }
  return [...groups.values()];
}
export function newModel() {
  return {
    key: crypto.randomUUID(),
    id: '',
    limit: 32768,
    art: false,
    features: { tools: true, stream: true, vision: false },
  };
}
export function validateGateway(g, groups, original) {
  const name = g.name.trim();
  if (!name) return '请填写网关名称';
  if (groups.some((other) => other.name !== original?.name && other.name === name))
    return '网关名称已存在';
  if (!endpoint(g.url)) return '请填写 HTTP 或 HTTPS 网关地址';
  const ids = g.models.map((m) => m.id.trim());
  if (ids.some((id) => !id || new TextEncoder().encode(id).length > 256))
    return '请填写有效的模型 ID';
  if (new Set(ids).size !== ids.length) return '同一网关的模型 ID 不能重复';
  if (g.models.some((m) => !/^\d+$/.test(m.limit) || m.limit < 256 || m.limit > 2000000))
    return '上下文长度应为 256 至 2,000,000 的整数';
  return '';
}
export function withoutGateway(data, original) {
  const profiles = Object.fromEntries(
    Object.entries(data.profiles || {}).filter(
      ([key, p]) => p.model && (p.gateway || key) !== original?.name,
    ),
  );
  const selected = Object.hasOwn(profiles, data.selected)
    ? data.selected
    : Object.keys(profiles)[0] || '';
  return {
    profiles,
    selected,
    local_only: endpoint(profiles[selected]?.base_url || '')?.local ?? true,
  };
}
export function saveGateway(data, g, original) {
  const { profiles } = withoutGateway(data, original);
  const address = endpoint(g.url);
  const source = original && data.profiles[original.models[0].key];
  const same = source && endpoint(source.base_url)?.base === address.base;
  const models = g.models.map((m) => ({ ...m, id: m.id.trim() }));
  const arts = models.filter((m) => m.art);
  const preferred = arts.find((m) => m.id === g.preferred) || arts[0];
  // Reuse a retained connection slot if every old model was replaced.
  if (source && !models.some((m) => Object.hasOwn(data.profiles, m.key)))
    models[0].key = original.models[0].key;
  for (const [index, m] of models.entries()) {
    // A renamed row keeps its other options. A replacement only reuses the connection slot.
    const p = data.profiles?.[g.models[index].key] ?? {};
    profiles[m.key] = {
      ...p,
      gateway: g.name.trim(),
      model_order: index,
      model: m.id,
      can_generate: m.art,
      image_model: preferred?.id || '',
      capabilities: m.features,
      context_limit: +m.limit,
      max_tokens:
        p.max_tokens && p.max_tokens < +m.limit
          ? p.max_tokens
          : Math.min(1024, Math.floor(m.limit / 2)),
      base_url: same ? source.base_url : address.base,
      auth_header: source?.auth_header,
      auth_prefix: source?.auth_prefix,
      allow_public: same ? (source.allow_public ?? !address.local) : !address.local,
    };
  }
  const selected = models.find((m) => m.key === data.selected)?.key || models[0].key;
  return { profiles, selected, local_only: address.local };
}
export function selectImage(data, model) {
  const active = data.profiles[data.selected];
  const profiles = Object.fromEntries(
    Object.entries(data.profiles).map(([k, p]) => [
      k,
      p.gateway === active.gateway && p.base_url === active.base_url
        ? { ...p, image_model: model }
        : p,
    ]),
  );
  return { ...data, profiles };
}
