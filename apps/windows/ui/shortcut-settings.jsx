import { useState } from 'react';
import { useHotkeyRecorder } from '@tanstack/react-hotkeys';
import { formatHotkey, parseHotkey } from '@tanstack/hotkeys';
import { Button } from '@atd/ui/components/button';
import { Kbd } from '@atd/ui/components/kbd';
import { post } from './bridge';

import { defaults } from './shortcuts';
const names = {
  launcher: '显示或隐藏 Piu',
  capture: '截图并复制',
  selection: '读取选中文字',
  toggle: '切换大小窗',
  new: '新对话',
  search: '搜索最近对话',
};
function label(key) {
  return key.replace('Control', 'Ctrl').replace('Space', '空格').replaceAll('+', ' + ');
}
function save(keys) {
  post('shortcuts', '', { keys });
}
export function ShortcutSettings({ shortcuts }) {
  const keys = shortcuts?.keys || defaults;
  const [current, record] = useState('');
  const [error, report] = useState('');
  const recorder = useHotkeyRecorder({
    platform: 'windows',
    onCancel: () => record(''),
    onRecord: (hotkey) => {
      const parsed = parseHotkey(hotkey, 'windows');
      const value = formatHotkey(parsed);
      record('');
      if (
        parsed.meta ||
        (!parsed.ctrl && !parsed.alt) ||
        !/^([A-Z0-9]|Space|Enter|F[1-9]|F1[01]|Tab|Escape|Backspace|Delete)$/.test(parsed.key)
      ) {
        report('请使用 Ctrl 或 Alt 搭配字母、数字、F1 至 F11、空格或回车。');
        return;
      }
      const conflict = Object.keys(keys).find((id) => id !== current && keys[id] === value);
      if (conflict) return report('已用于「' + names[conflict] + '」');
      if (value === 'Control+S') return report('Ctrl + S 已用于保存文档');
      if (['Alt+Tab', 'Alt+F4', 'Control+Alt+Delete'].includes(value))
        return report('该组合键由 Windows 保留。');
      if (value !== keys[current]) save({ ...keys, [current]: value });
    },
  });
  return (
    <>
      <div className="flex items-center justify-between gap-3">
        <div>
          <h3 className="font-medium">自定义快捷键</h3>
        </div>
        <Button
          size="sm"
          variant="ghost"
          disabled={recorder.isRecording}
          onClick={() => {
            report('');
            save(defaults);
          }}
        >
          恢复默认
        </Button>
      </div>
      {(error || shortcuts?.error) && (
        <p role="alert" className="text-sm text-destructive">
          {error || shortcuts.error}
        </p>
      )}
      <div className="divide-y">
        {Object.entries(names).map(([id, title]) => (
          <div key={id} className="flex flex-wrap items-center justify-between gap-2 py-2.5">
            <span>
              {title}
              {shortcuts?.unavailable?.includes(id) && (
                <span className="ml-2 text-xs text-destructive">不可用</span>
              )}
            </span>
            <Button
              size="sm"
              variant="outline"
              data-recording={recorder.isRecording && current === id}
              aria-label={'录制' + title}
              disabled={recorder.isRecording && current !== id}
              onClick={() => {
                if (recorder.isRecording) {
                  recorder.cancelRecording();
                  return;
                }
                report('');
                record(id);
                recorder.startRecording();
              }}
            >
              {recorder.isRecording && current === id ? '按下组合键…' : label(keys[id])}
            </Button>
          </div>
        ))}
      </div>
      {shortcuts?.backup && (
        <p className="text-xs text-muted-foreground">
          备用唤起键 · {shortcuts.backup.replace('Space', '空格')}
        </p>
      )}
      <div className="divide-y text-xs text-muted-foreground">
        {Object.entries({
          打开聊天小窗: '双按 Enter',
          选择快捷操作: '← ↑ ↓ →',
          执行快捷操作: 'Enter',
          发送: 'Enter',
          换行: 'Shift + Enter',
          命令与技能: '/',
          采用回复建议: 'Tab',
          关闭窗口: 'Esc',
          选区快捷处理: 'Alt + 右键',
        }).map(([title, key]) => (
          <div key={title} className="flex items-center justify-between py-2">
            {title}
            <Kbd>{key}</Kbd>
          </div>
        ))}
      </div>
    </>
  );
}
