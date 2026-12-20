import { useRef, useState } from 'react';
import { Bot, Upload } from 'lucide-react';
import { Button } from '@atd/ui/components/button';

export function BotAvatar({ bot, className = 'size-5', fallback: Icon = Bot }) {
  return bot?.avatar ? (
    <img src={bot.avatar} alt="" className={'shrink-0 rounded-full object-cover ' + className} />
  ) : (
    <Icon className={className} />
  );
}

export function AvatarField({ value, change }) {
  const file = useRef(null);
  const [issue, setIssue] = useState('');
  const [pending, setPending] = useState(false);
  async function choose(e) {
    const picked = e.target.files[0];
    e.target.value = '';
    if (!picked) return;
    if (
      picked.size > 8 * 1024 * 1024 ||
      !['image/jpeg', 'image/png', 'image/webp'].includes(picked.type)
    )
      return setIssue('请选择 8 MiB 以内的 PNG、JPEG 或 WebP 图片。');
    setPending(true);
    try {
      const bitmap = await createImageBitmap(picked);
      const edge = Math.min(bitmap.width, bitmap.height);
      const canvas = document.createElement('canvas');
      canvas.width = canvas.height = 112;
      const ctx = canvas.getContext('2d');
      ctx.fillStyle = 'white';
      ctx.fillRect(0, 0, 112, 112);
      ctx.drawImage(
        bitmap,
        (bitmap.width - edge) / 2,
        (bitmap.height - edge) / 2,
        edge,
        edge,
        0,
        0,
        112,
        112,
      );
      bitmap.close();
      const avatar = canvas.toDataURL('image/jpeg', 0.84);
      if (avatar.length > 24576) throw new Error();
      change(avatar);
      setIssue('');
    } catch {
      setIssue('无法读取头像，请换一张图片。');
    } finally {
      setPending(false);
    }
  }
  return (
    <div className="flex flex-wrap items-center gap-3">
      <span className="grid size-14 place-items-center rounded-full bg-muted">
        <BotAvatar bot={value} className={value.avatar ? 'size-14' : 'size-6'} />
      </span>
      <input
        ref={file}
        type="file"
        className="hidden"
        aria-label="选择头像文件"
        accept="image/png,image/jpeg,image/webp"
        onChange={choose}
      />
      <Button size="sm" variant="outline" disabled={pending} onClick={() => file.current?.click()}>
        <Upload />
        {value.avatar ? '更换头像' : '上传头像'}
      </Button>
      {value.avatar && (
        <Button size="sm" variant="ghost" disabled={pending} onClick={() => change('')}>
          移除头像
        </Button>
      )}
      {issue && (
        <span role="alert" className="text-xs text-destructive">
          {issue}
        </span>
      )}
    </div>
  );
}
