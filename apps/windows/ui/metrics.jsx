import { useState } from 'react';
import { Archive, ChevronDown, Activity, Layers3 } from 'lucide-react';
import { Button } from './hint-button';
const format = (n) => n.toLocaleString('en-US');
function firstToken({ first_token_ms: ms, streamed, live }) {
  if (streamed === false) return '非流式';
  if (ms == null) return live ? '统计中' : '暂无数据';
  if (ms < 1) return '< 1 ms';
  return ms < 1000 ? Math.round(ms) + ' ms' : (ms / 1000).toFixed(2) + ' s';
}

export function Metrics({ model, stats: s, compact, disabled }) {
  const [details, set] = useState(false);
  if (!s.window) return <div>暂无上下文数据</div>;
  const pct = Math.min(100, (s.used / s.window) * 100),
    mark = (s.threshold / s.window) * 100,
    left = s.threshold - s.used;
  const near = left / s.window < 0.08;
  const unavailable = s.live ? '统计中' : s.model ? '未上报' : '暂无数据';
  const estimate = s.estimated ? '≈ ' : '';
  return (
    <div className="usage">
      <div className="usage-row">
        <strong>上下文用量</strong>
        <span className="muted">{s.model || model}</span>
      </div>
      <div className="usage-row amount">
        <div>
          <b>
            {s.used ? '≈ ' : ''}
            {format(s.used)}
          </b>
          <span className="muted"> / {format(s.window)} tokens</span>
        </div>
        <strong>{pct.toFixed(1)}%</strong>
      </div>
      <div
        className="track"
        style={{ '--used': pct + '%', '--mark': mark + '%' }}
        title={'预计压缩阈值 ' + format(s.threshold) + ' tokens'}
      >
        <meter className="sr-only" aria-label="上下文用量" value={s.used} min={0} max={s.window} />
        <div className="fill" />
        <div className="reserved" />
        <i />
      </div>
      <div className={'usage-row room ' + (near ? 'near' : '')}>
        <span>距自动压缩约剩</span>
        <strong>{format(Math.max(0, left))} tokens</strong>
      </div>
      <div className="metrics">
        <div>
          <span>
            <Activity />
            生成速度
          </span>
          <b>{s.speed == null ? unavailable : estimate + s.speed.toFixed(1)}</b>
          {s.speed != null && ' token/s'}
        </div>
        <div>
          <span>
            <Layers3 />
            缓存命中率
          </span>
          <b>{s.rate == null ? unavailable : +s.rate.toFixed(1) + '%'}</b>
        </div>
      </div>
      <div className="usage-row pt-3">
        <span className="text-muted-foreground">首 Token 用时</span>
        <strong>{firstToken(s)}</strong>
      </div>
      <button className="usage-row expand" aria-expanded={details} onClick={() => set(!details)}>
        最近一次请求明细
        <ChevronDown size={14} />
      </button>
      {details && (
        <div className="breakdown">
          <div className="usage-row">
            预计压缩阈值<span>{format(s.threshold)} tokens</span>
          </div>
          <div className="usage-row">
            回复预留<span>{format(s.reserve)} tokens</span>
          </div>
          <div className="usage-row">
            输出量 / 生成时长
            <span>
              {(s.out == null ? unavailable : estimate + format(s.out) + ' tokens') +
                ' / ' +
                (s.seconds == null ? unavailable : s.seconds.toFixed(2) + ' s')}
            </span>
          </div>
          <div className="usage-row">
            缓存读取 / 总输入
            <span>
              {(s.hit == null ? unavailable : format(s.hit)) +
                ' / ' +
                (s.total == null ? unavailable : format(s.total))}
            </span>
          </div>
          {s.write != null && (
            <div className="usage-row">
              其中新写入缓存<span>{format(s.write)} tokens</span>
            </div>
          )}
          <p>
            首 Token 用时从发起请求算到收到首个有效生成分片，非流式回复无法测量。
            {s.estimated && '输出量按文本长度估算。'}
            {s.speed != null &&
              (s.request_time ? '速度按请求耗时估算，包含等待时间。' : '速度按首末分片间隔估算。')}
            {s.model && !s.live && s.rate == null && '网关未提供完整的缓存统计。'}
            上下文为估算值，满足压缩条件后按输入预算的 90% 触发。
          </p>
        </div>
      )}
      <Button
        variant="secondary"
        size="sm"
        className="w-full"
        onClick={compact}
        disabled={disabled}
      >
        <Archive />
        压缩对话
      </Button>
    </div>
  );
}
