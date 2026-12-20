import { useState } from 'react';
export function useBotWork() {
  const [tasks, setTasks] = useState({});
  function update(id, patch) {
    if (!id) return;
    setTasks((old) => {
      const next = { ...old };
      if (!patch) delete next[id];
      else next[id] = { ...old[id], ...patch };
      return next;
    });
  }
  function graph(id, g) {
    update(id, {
      workers: g.workers.map(({ botId, name, state, task, source, tasks }) => ({
        botId: botId ?? (!g.flow ? name : null),
        state,
        task,
        source,
        tasks,
      })),
      flow: g.flow,
    });
  }
  function restore(pending) {
    setTasks((old) => ({
      ...pending,
      ...Object.fromEntries(Object.entries(old).filter(([, t]) => !t.pending)),
    }));
  }
  return { tasks, update, graph, restore };
}
