import { useEffect, useState } from 'react';

// One clock per visible list, regardless of how many conversations it contains.
export function useMessageClock(enabled = true) {
  const [now, setNow] = useState(() => Date.now() / 1000);
  useEffect(() => {
    if (!enabled) return;
    function refresh() {
      if (!document.hidden) setNow(Date.now() / 1000);
    }
    const timer = setInterval(refresh, 30000);
    window.addEventListener('focus', refresh);
    document.addEventListener('visibilitychange', refresh);
    return () => {
      clearInterval(timer);
      window.removeEventListener('focus', refresh);
      document.removeEventListener('visibilitychange', refresh);
    };
  }, [enabled]);
  return now;
}

export function messageAge(seconds) {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return '刚刚';
  if (minutes < 60) return minutes + '分钟';
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return hours + '小时' + (minutes % 60 ? (minutes % 60) + '分钟' : '');
  const days = Math.floor(hours / 24);
  return days + '天' + (days < 7 && hours % 24 ? (hours % 24) + '小时' : '');
}
