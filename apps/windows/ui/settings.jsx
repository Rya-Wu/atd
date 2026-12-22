import { BrowserSettings } from './browser-settings';
import { Gateway } from './gateway';
import { ShortcutSettings } from './shortcut-settings';
import { SkillUpload } from './skill-upload';
import { McpSettings } from './mcp';
import { Permissions } from './permissions';
import { Switch } from '@atd/ui/components/switch';
import { BotSettings } from './bot';
import { Automation } from './automation';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@atd/ui/components/select';
const fieldClass =
  'text-sm font-normal text-foreground focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/15';
function Choice({ options, value, onChange, label }) {
  return (
    <div className="grid min-w-0 gap-1 text-xs font-medium">
      {label}
      <Select value={value} onValueChange={onChange}>
        <SelectTrigger aria-label={label} className={'w-full ' + fieldClass}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent className="bg-background">
          {options.map(([key, title]) => (
            <SelectItem key={key} value={key}>
              {title}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}
export function Settings({
  modal,
  selectTab,
  data,
  configure,
  configuring,
  bots,
  botWork,
  switchBot,
  request,
  busy,
  listing,
  skills,
  setSkills,
  servers,
  spaces,
  spaceAction,
  shortcuts,
  clipboard,
  setClipboard,
  modelRanking,
  changeRanking,
  hintEnabled,
  setHintEnabled,
}) {
  const manage = (cmd, saved, options = {}) => request('manage', cmd, options, saved);
  if (modal === '模型设置')
    return <Gateway {...{ data, configure, configuring, busy, fieldClass }} />;
  if (modal === 'Bot')
    return (
      <BotSettings
        profiles={data.profiles || {}}
        {...{
          bots,
          switchBot,
          manage,
          busy: botWork.blocked,
          fieldClass,
          skills,
          servers,
          botWork,
        }}
      />
    );
  if (modal === '设置')
    return (
      <div className="divide-y">
        {[
          ['clipboard-import', '快捷输入框自动带入剪贴板', clipboard, setClipboard],
          ['model-ranking', '模型推荐快捷操作', modelRanking, changeRanking],
          ['reply-hints', '智能回复建议', hintEnabled, setHintEnabled],
        ].map(([id, title, on, save]) => (
          <label key={id} htmlFor={id} className="flex items-center justify-between gap-4 py-3">
            <span className="font-medium">{title}</span>
            <Switch id={id} checked={on} onCheckedChange={save} disabled={busy} />
          </label>
        ))}
      </div>
    );
  if (modal === '快捷键') return <ShortcutSettings shortcuts={shortcuts} />;
  if (modal === '权限')
    return <Permissions {...{ spaces, spaceAction, busy, selectTab, clipboard, setClipboard }} />;
  if (modal === '浏览器') return <BrowserSettings />;
  if (modal === 'Skills') return <SkillUpload {...{ skills, setSkills, bots, manage, busy }} />;
  if (modal === 'MCP') return <McpSettings {...{ manage, busy, grants: servers }} />;
  if (modal === '自动化')
    return <Automation {...{ request, listing, bots, busy, fieldClass, Choice }} />;
  return null;
}
