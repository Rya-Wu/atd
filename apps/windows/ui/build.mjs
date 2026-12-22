import fs from 'node:fs';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
process.chdir(fileURLToPath(new URL('.', import.meta.url)));
const deps = path.resolve('node_modules');
const { build } = createRequire(deps + '/esbuild/package.json')('esbuild');
const ui = path.resolve('../../../packages/ui/src');
const css =
  fs
    .readFileSync(ui + '/styles.css', 'utf8')
    .replace(/@source .*;/g, '')
    .replace("@import 'tailwindcss';", "@import 'tailwindcss' source(none);") +
  '\n' +
  fs.readFileSync('theme.css', 'utf8') +
  fs.readFileSync('swarm.css', 'utf8') +
  fs.readFileSync('flow-editor.css', 'utf8') +
  fs.readFileSync('answers/style.css', 'utf8') +
  '\n@source "./*.jsx";\n@source "./answers/*.jsx";\n@source "./node_modules/streamdown/dist/*.js";\n@source "../../../packages/ui/src/components";';
const sheet = execFileSync(deps + '/.bin/tailwindcss', ['-i', '-', '--minify'], {
  input: css,
  encoding: 'utf8',
  env: { ...process.env, NODE_PATH: deps },
});
// Keep the standalone parsers out of the main-thread startup path. The worker
// is embedded as text so the installer still ships a single offline document.
const formatter = await build({
  entryPoints: ['format-worker.js'],
  target: 'chrome109',
  bundle: true,
  minify: true,
  metafile: true,
  write: false,
});
const js = await build({
  entryPoints: ['app.jsx'],
  target: 'chrome109',
  tsconfigRaw: { compilerOptions: { jsx: 'react-jsx' } },
  bundle: true,
  metafile: true,
  write: false,
  jsx: 'automatic',
  minify: true,
  alias: {
    '@atd/ui': ui,
    react: deps + '/react',
    'react-dom': deps + '/react-dom',
    'radix-ui': deps + '/radix-ui',
  },
  nodePaths: [deps],
  loader: { '.png': 'dataurl' },
  plugins: [
    {
      name: 'omit-unused-math-fonts',
      setup(ctx) {
        ctx.onResolve({ filter: /^katex\/dist\/katex\.min\.css$/ }, () => ({
          path: 'math',
          namespace: 'unused',
        }));
        ctx.onLoad({ filter: /.*/, namespace: 'unused' }, () => ({
          contents: '',
          loader: 'empty',
        }));
      },
    },
  ],
  define: {
    'process.env.NODE_ENV': '"production"',
    'process.env.ATD_FORMAT_WORKER': JSON.stringify(formatter.outputFiles[0].text),
  },
});
const script = js.outputFiles[0].text.replaceAll('</script', '<\\/script');
const guard = `window.addEventListener('error',function(e){if(!window.atdMounted&&window.chrome&&window.chrome.webview)window.chrome.webview.postMessage({op:'bootError',text:e.message.slice(0,160)+' ('+e.lineno+':'+e.colno+')'})});`;
const hash = (source) => createHash('sha256').update(source).digest('base64');
const html = `<!doctype html><html lang="zh-CN"><meta charset="UTF-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'sha256-${hash(guard)}' 'sha256-${hash(script)}'; style-src 'unsafe-inline'; img-src data: blob:; frame-src about:; worker-src blob:; font-src data:; base-uri 'none'; form-action 'none'"><title>Piu</title><style>${sheet}\n${fs.readFileSync(deps + '/streamdown/styles.css', 'utf8')}</style><div id="root"></div><script>${guard}</script><script>${script}</script></html>`;
fs.writeFileSync('workbench.html', html);
if (process.env.ATD_UI_INPUTS)
  fs.writeFileSync(
    process.env.ATD_UI_INPUTS,
    JSON.stringify(Object.keys({ ...js.metafile.inputs, ...formatter.metafile.inputs })),
  );
