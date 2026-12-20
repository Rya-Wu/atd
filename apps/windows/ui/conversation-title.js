// Older runs and background updates can arrive before origin metadata is available.
export function conversationTitle(raw, key, spaces) {
  const tagged = spaces.automated?.includes(key);
  const title =
    tagged || spaces.threads?.[key] == null
      ? raw.replace(/^\[(daily|weekday|git|feishu|every|idle|watch|after)\] /, '')
      : raw;
  return { title, automated: tagged || title !== raw };
}
