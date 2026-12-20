import { useMemo, useState } from 'react';
import { Button } from '@atd/ui/components/button';
import { Kbd } from '@atd/ui/components/kbd';
import { ChevronDown, ChevronUp } from 'lucide-react';
import { recommend } from './quick-actions';
import {
  Select,
  SelectTrigger,
  SelectValue,
  SelectItem,
  SelectContent,
} from '@atd/ui/components/select';
export function ReplyHint({ hint, launcher }) {
  return (
    <div
      id="atd-reply-hint"
      className={
        'pointer-events-none absolute inset-x-3 flex items-center gap-1 text-muted-foreground/75 ' +
        (launcher ? 'text-reading top-2' : '@2xl:text-reading top-3 text-sm leading-6')
      }
    >
      <span className="truncate">{hint}</span>
      <Kbd className="ml-auto">Tab</Kbd>
      <span className="text-xs whitespace-nowrap">采用</span>
    </div>
  );
}
export function Recommendations({ image, imageHint, material, quickAction, ocrState, blocked }) {
  const [language, setLanguage] = useState('auto');
  const reading = ocrState === 'working';
  const issue = { empty: '未发现文字', error: '识别失败', timeout: '识别超时' }[ocrState];
  const [expanded, expand] = useState(false);
  const content = image ? imageHint : material.text;
  const picture = !!image;
  const actions = useMemo(() => recommend(content, picture), [content, picture]);
  const More = expanded ? ChevronUp : ChevronDown;
  return (
    <div className="flex max-h-32 w-full min-w-0 flex-wrap items-center gap-1.5 overflow-y-auto px-2 py-1.5">
      {reading ? (
        <>
          <output className="text-xs text-muted-foreground">正在本地识别…</output>
          <Button size="xs" variant="outline" onClick={() => quickAction('cancelOcr')}>
            取消识别
          </Button>
        </>
      ) : (
        <>
          {image && issue && (
            <div className="flex w-full items-center gap-2">
              <span role="alert" className="text-xs text-status-amber">
                {issue}
              </span>
              <Select value={language} onValueChange={setLanguage}>
                <SelectTrigger size="sm" aria-label="识别语言">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="auto">自动选择</SelectItem>
                  <SelectItem value="zh-CN">简体中文</SelectItem>
                  <SelectItem value="en-US">English</SelectItem>
                </SelectContent>
              </Select>
            </div>
          )}
          {actions.slice(0, expanded ? actions.length : 3).map(([id, title, Icon], index) => (
            <Button
              key={id}
              variant={index === 0 ? 'default' : 'outline'}
              title={index === 0 ? '推荐操作 · ' + title : title}
              size="xs"
              disabled={blocked}
              onClick={() => quickAction(id, id === 'ocr' ? language : undefined)}
            >
              <Icon />
              {id === 'ocr' && issue ? '重试识字' : title}
            </Button>
          ))}
          <Button
            variant="ghost"
            size="xs"
            aria-expanded={expanded}
            onClick={() => expand(!expanded)}
          >
            {expanded ? '收起' : '更多'}
            <More />
          </Button>
        </>
      )}
    </div>
  );
}
