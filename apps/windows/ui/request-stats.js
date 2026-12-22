export function stats(profile, context) {
  const { used = 0, metrics: m = {} } = context;
  const budget =
    context.limit || Math.max(0, (profile?.context_limit || 0) - (profile?.max_tokens || 0));
  const window =
    m.window >= budget
      ? m.window
      : profile?.context_limit >= budget
        ? profile.context_limit
        : budget;
  const threshold = Math.ceil(budget * 0.9);
  return { ...m, window, used, threshold, reserve: window - budget };
}
