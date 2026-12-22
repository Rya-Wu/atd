import { Graph, layout } from '@dagrejs/dagre';
import { Button } from './hint-button';
import { post } from './bridge';
import { Copy } from 'lucide-react';
import { memo, useEffect, useId, useRef, useState } from 'react';
import { ScrollArea } from '@atd/ui/components/scroll-area';

// Use a bounded data format. The model supplies labels and indices, never SVG.
function diagram(source) {
  if (!source || source.length > 8192) return null;
  try {
    const { nodes, edges } = JSON.parse(source);
    if (
      !Array.isArray(nodes) ||
      !nodes.length ||
      nodes.length > 40 ||
      !Array.isArray(edges) ||
      edges.length > 64
    )
      return null;
    const graph = new Graph().setGraph({ rankdir: 'TB', ranksep: 42, marginx: 12, marginy: 12 });
    for (const [index, label] of nodes.entries()) {
      if (typeof label !== 'string' || !label.trim() || label.length > 64) return null;
      const lines = Array.from(label).reduce((rows, c, i) => {
        if (i % 12 === 0) rows.push('');
        rows[rows.length - 1] += c;
        return rows;
      }, []);
      graph.setNode(String(index), { width: 186, height: lines.length * 20 + 18, lines });
    }
    for (const pair of edges) {
      if (
        !Array.isArray(pair) ||
        pair.length !== 2 ||
        !pair.every((v) => Number.isInteger(v) && v >= 0 && v < nodes.length)
      )
        return null;
      graph.setEdge(String(pair[0]), String(pair[1]), {});
    }
    layout(graph);
    return graph;
  } catch {
    return null;
  }
}

async function chartPng(svg) {
  // Standalone SVG images cannot inherit the WebView's theme or typography.
  const clone = svg.cloneNode(true);
  const originals = [svg, ...svg.querySelectorAll('*')];
  [clone, ...clone.querySelectorAll('*')].forEach((node, i) => {
    const style = getComputedStyle(originals[i]);
    for (const key of ['color', 'fill', 'stroke', 'fontFamily', 'fontSize', 'fontWeight']) {
      node.style[key] = style[key];
    }
  });
  const blob = new Blob([new XMLSerializer().serializeToString(clone)], { type: 'image/svg+xml' });
  const image = new Image();
  image.src = URL.createObjectURL(blob);
  try {
    await image.decode();
    const canvas = document.createElement('canvas');
    const scale = Math.min(
      2,
      8192 / Math.max(image.width, image.height),
      Math.sqrt(16000000 / (image.width * image.height)),
    );
    canvas.width = Math.ceil(image.width * scale);
    canvas.height = Math.ceil(image.height * scale);
    const ctx = canvas.getContext('2d');
    ctx.fillStyle = getComputedStyle(svg.closest('.bg-background')).backgroundColor;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
    return await new Promise((resolve, reject) =>
      canvas.toBlob((data) => (data ? resolve(data) : reject(new Error('PNG'))), 'image/png'),
    );
  } finally {
    URL.revokeObjectURL(image.src);
  }
}

export const Flowchart = memo(function Flowchart({ source }) {
  const arrow = useId();
  const svg = useRef(null);
  const [copied, report] = useState(null);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => report(null), 1500);
    return () => clearTimeout(timer);
  }, [copied]);
  const label = copied?.source === source ? copied.label : '复制';
  async function copy() {
    try {
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': chartPng(svg.current) })]);
      post('clipboardUsed');
      report({ source, label: '已复制' });
    } catch {
      report({ source, label: '复制失败' });
    }
  }
  const graph = diagram(source);
  if (!graph) return null;
  const { width, height } = graph.graph();
  return (
    <div className="grid min-w-0">
      <div className="flex min-h-8 items-center justify-between px-3 py-1 text-xs text-muted-foreground">
        <span>流程图</span>
        <Button variant="ghost" size="xs" onClick={copy}>
          <Copy /> <span aria-live="polite">{label}</span>
        </Button>
      </div>
      <ScrollArea orientation="horizontal" className="mx-2 mb-1 rounded-lg border bg-background">
        <svg
          ref={svg}
          role="img"
          aria-label="流程图"
          width={width}
          height={height}
          className="mx-auto text-status-blue"
        >
          <defs>
            <marker id={arrow} markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto">
              <path d="M0,0 L8,4 L0,8 Z" fill="currentColor" />
            </marker>
          </defs>
          {graph.edges().map((edge) => (
            <polyline
              key={edge.v + '-' + edge.w}
              points={graph
                .edge(edge)
                .points.map((p) => p.x + ',' + p.y)
                .join(' ')}
              markerEnd={'url(#' + arrow + ')'}
              stroke="currentColor"
              strokeWidth="1.4"
              fill="none"
            />
          ))}
          {graph.nodes().map((id) => {
            const node = graph.node(id);
            return (
              <g key={id} transform={'translate(' + node.x + ' ' + node.y + ')'}>
                <rect
                  x={-node.width / 2}
                  y={-node.height / 2}
                  width={node.width}
                  height={node.height}
                  rx="11"
                  className="fill-status-blue/5 stroke-status-blue/40"
                />
                {node.lines.map((line, i) => (
                  <text
                    key={i}
                    className="fill-foreground text-xs"
                    textAnchor="middle"
                    y={(i - (node.lines.length - 1) / 2) * 20 + 4}
                  >
                    {line}
                  </text>
                ))}
              </g>
            );
          })}
        </svg>
      </ScrollArea>
    </div>
  );
});
