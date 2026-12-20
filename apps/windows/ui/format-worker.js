import { format } from 'prettier/standalone';
import babel from 'prettier/plugins/babel';
import estree from 'prettier/plugins/estree';
import html from 'prettier/plugins/html';
import postcss from 'prettier/plugins/postcss';

const parsers = {
  json: 'json-stringify',
  jsonc: 'jsonc',
  javascript: 'babel',
  typescript: 'babel-ts',
  html: 'html',
  css: 'css',
};

self.onmessage = async ({ data: { text, language } }) => {
  try {
    if (language === 'json') {
      // Validate without reserializing. A JSON.parse/stringify round trip
      // rounds large IDs and discards duplicate keys.
      try {
        JSON.parse(text);
      } catch {
        if (!/^(?:[ \t]*[[{])?[ \t]*\/[/*]/m.test(text)) throw new Error('Invalid JSON');
        language = 'jsonc';
      }
    }
    const options = {
      plugins: [babel, estree, html, postcss],
      printWidth: 72,
      embeddedLanguageFormatting: 'off',
    };
    let body;
    try {
      body = await format(text, { ...options, parser: parsers[language] });
    } catch (error) {
      if (language !== 'javascript') throw error;
      language = 'typescript';
      body = await format(text, { ...options, parser: parsers[language] });
    }
    if (body.length > 512 * 1024) {
      self.postMessage({ error: '格式化结果太长，请分段处理。' });
      return;
    }
    self.postMessage({ language, body: body.trimEnd() });
  } catch {
    const label = language === 'json' || language === 'jsonc' ? 'JSON ' : '代码';
    self.postMessage({ error: label + '格式有误，请检查语法后重试。' });
  }
};
