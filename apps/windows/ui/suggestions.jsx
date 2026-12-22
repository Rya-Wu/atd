import { useImperativeHandle, useState } from 'react';
import { Button } from './hint-button';
import { Kbd } from '@atd/ui/components/kbd';
import { ChevronDown, ChevronUp } from 'lucide-react';
export function ReplyHint({ hint, launcher }) {
  return (
    <div
      id="atd-reply-hint"
      className={
        'pointer-events-none absolute inset-x-3 flex items-center gap-1 text-muted-foreground/75 ' +
        (launcher ? 'text-reading top-2' : 'text-reading top-3 @2xl:text-base')
      }
    >
      <span className="truncate">{hint}</span>
      <Kbd className="ml-auto">Tab</Kbd>
      <span className="text-xs whitespace-nowrap">采用</span>
    </div>
  );
}
export function Recommendations({ ref, ranked, quickAction, blocked }) {
  const [expanded, expand] = useState(false);
  const [frozen, freeze] = useState(null);
  const actions = frozen || ranked;
  const [selected, select] = useState('');
  const current = Math.max(
    0,
    actions.findIndex(([id]) => id === selected),
  );
  useImperativeHandle(ref, () => ({
    move(step) {
      freeze(actions);
      const next = (current + step + actions.length) % actions.length;
      if (next >= 3) expand(true);
      select(actions[next][0]);
    },
    run() {
      if (!blocked) quickAction(actions[current][0]);
    },
  }));
  const More = expanded ? ChevronUp : ChevronDown;
  return (
    <div className="flex max-h-32 w-full min-w-0 flex-wrap items-center gap-1.5 overflow-y-auto px-2 py-1.5">
      {actions.slice(0, expanded ? actions.length : 3).map(([id, title, Icon], index) => (
        <Button
          key={id}
          variant={index === current ? 'default' : 'outline'}
          aria-pressed={index === current}
          ref={
            index === current && selected
              ? (node) => {
                  node?.scrollIntoView({ block: 'nearest' });
                }
              : undefined
          }
          title={index === 0 ? '推荐操作 · ' + title : title}
          size="xs"
          disabled={blocked}
          onClick={() => quickAction(id)}
        >
          <Icon />
          {title}
        </Button>
      ))}
      <Button
        variant="ghost"
        size="xs"
        aria-expanded={expanded}
        onClick={() => {
          if (expanded && current >= 3) select('');
          expand(!expanded);
        }}
      >
        {expanded ? '收起' : '更多'}
        <More />
      </Button>
    </div>
  );
}
