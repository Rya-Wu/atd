import { useEffect, useRef, useState } from 'react';
import { query } from './bridge';

export function useMemberQuery({ task, key, role, bot, context }) {
  const [messages, setMessages] = useState([]);
  const [busy, setBusy] = useState(Boolean(task && key));
  const [error, fail] = useState('');
  const cancel = useRef(null);
  function receive(result) {
    cancel.current = null;
    setBusy(false);
    if (result.error) return fail(result.error);
    try {
      setMessages(JSON.parse(result.info));
    } catch {
      fail('成员记录读取失败');
    }
  }
  useEffect(() => {
    if (!task || !key) return;
    cancel.current = query(
      'memberChat',
      JSON.stringify({ key, role: '', bot: '', context: '', text: '', revision: 0 }),
      receive,
      task,
    );
    return () => {
      cancel.current?.();
      cancel.current = null;
    };
  }, [task, key]);
  function send(value) {
    const text = value.trim();
    if (!text || !task || !key || busy || cancel.current) return false;
    const data = {
      key,
      role: role || '子代理',
      bot: bot || '',
      context: context || '',
      text,
      revision: messages.length,
    };
    setBusy(true);
    fail('');
    cancel.current = query('memberChat', JSON.stringify(data), receive, task);
    return true;
  }
  return { messages, busy, error, send };
}
