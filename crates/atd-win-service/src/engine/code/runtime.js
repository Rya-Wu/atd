// The driver has no native bindings. Only the parent may dispatch requests.
// Snapshot each argument at invocation so later mutations cannot change a plan.
(() => {
  'use strict';
  const parse = JSON.parse;
  const stringify = JSON.stringify;
  const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;
  let values;
  let output = '';
  let progress = '';
  let clipped = false;
  const stop = new Error('exit');
  let queue = [];
  let waiting = [];
  let resume;
  let done = false;
  let failure;
  const text = (...args) => {
    if (clipped) return;
    const line = args.map((v) => (typeof v === 'string' ? v : stringify(v))).join(' ');
    if (output.length + line.length >= 32768) {
      let tail = line.slice(0, 32768 - output.length);
      if (/[\uD800-\uDBFF]$/.test(tail)) tail = tail.slice(0, -1);
      output += tail + '\n[Output truncated. Filter or slice results.]\n';
      clipped = true;
      return;
    }
    output += line + '\n';
  };
  const fail = (err) => {
    if (err === stop) done = true;
    else failure = String(err).slice(0, 2048);
  };
  const finish = (result) => {
    if (result !== undefined) text(result);
    done = true;
  };
  const start = ({ code, names, saved, input, check }) => {
    const tools = Object.create(null);
    values = Object.assign(Object.create(null), saved);
    const store = (key, value) => {
      if (typeof key !== 'string' || !key || key.length > 128) throw Error('Invalid store key');
      values[key] = parse(stringify(value));
      if (stringify(values).length > 65536) throw Error('Store limit exceeded');
    };
    const load = (key) => (values[key] === undefined ? undefined : parse(stringify(values[key])));
    const yieldControl = () =>
      new Promise((resolve, reject) => {
        if (resume) return reject(Error('A yield is already pending'));
        resume = resolve;
      });
    for (const name of names) {
      tools[name] = (args = {}) =>
        new Promise((resolve, reject) => {
          const request = parse(stringify({ name, args }));
          queue.push(request);
          waiting.push({ resolve, reject });
        });
    }
    const console = Object.freeze({ log: text, info: text, warn: text, error: text });
    const exit = () => {
      throw stop;
    };
    const notify = (message) => {
      progress = String(message).slice(0, 512);
    };
    if (input != null || check) {
      // Compile without invocation during installation. Arguments are always
      // passed as data and custom tools cannot access the turn's script store.
      const runTool = new AsyncFunction('input', 'tools', '"use strict";\n' + code);
      if (check) {
        done = true;
        return;
      }
      runTool(input, Object.freeze(tools)).then(finish).catch(fail);
      return;
    }
    const run = new AsyncFunction(
      'tools',
      'text',
      'store',
      'load',
      'yield_control',
      'console',
      'exit',
      'notify',
      '"use strict";\n' + code,
    );
    run(Object.freeze(tools), text, store, load, yieldControl, console, exit, notify)
      .then(finish)
      .catch(fail);
  };
  return (input) => {
    if (input !== undefined) {
      try {
        const data = parse(input);
        if (data.code !== undefined) start(data);
        else if (data.length) {
          const batch = waiting;
          waiting = [];
          data.forEach(({ ok, output }, i) => {
            if (ok) batch[i].resolve(output);
            else batch[i].reject(Error(output));
          });
        } else {
          const next = resume;
          resume = undefined;
          next();
        }
      } catch (err) {
        fail(err);
      }
      return;
    }
    if (failure !== undefined) return stringify({ error: failure, output });
    if (done && (queue.length || resume))
      return stringify({ error: 'Await every tool and yield', output });
    if (queue.length) {
      const calls = queue;
      queue = [];
      const packet = stringify({ calls, progress });
      progress = '';
      return packet;
    }
    const result = { output };
    output = '';
    clipped = false;
    if (done) result.saved = values;
    else if (resume) result.pause = true;
    else result.error = 'Unresolved promise. Await tools or return a result.';
    return stringify(result);
  };
})();
