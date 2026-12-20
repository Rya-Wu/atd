import { useEffect, useLayoutEffect, useRef, useState } from 'react';

// The worker owns decoding, resampling and encoding. The composer can display
// the original blob immediately, before its bounded PNG is ready for the host.
function convert() {
  self.onmessage = async ({ data: file }) => {
    try {
      if (file.type === 'fileImage') {
        const decoded = atob(file.data);
        const bytes = new Uint8Array(decoded.length);
        for (let i = 0; i < decoded.length; i++) bytes[i] = decoded.charCodeAt(i);
        file = new File([bytes], file.name, { type: file.mime });
      }
      const bitmap = await createImageBitmap(file);
      let scale = Math.min(1, Math.sqrt(4000000 / (bitmap.width * bitmap.height)));
      let blob = file;
      if (file.type !== 'image/png' || file.size > 4000000 || scale < 1) {
        do {
          const canvas = new OffscreenCanvas(
            Math.max(1, Math.floor(bitmap.width * scale)),
            Math.max(1, Math.floor(bitmap.height * scale)),
          );
          canvas.getContext('2d').drawImage(bitmap, 0, 0, canvas.width, canvas.height);
          blob = await canvas.convertToBlob({ type: 'image/png' });
          scale *= 0.8;
        } while (blob.size > 4000000);
      }
      bitmap.close();
      self.postMessage(new self.FileReaderSync().readAsDataURL(blob).split(',')[1]);
    } catch {
      self.postMessage('');
    }
  };
}

export function usePaste({ busy, approval, notice, post, task }) {
  const [image, set] = useState(''),
    [pasting, wait] = useState(false);
  const worker = useRef(null),
    active = useRef(null);
  useLayoutEffect(() => {
    active.current = { task, busy, approval, image, pasting };
  }, [task, busy, approval, image, pasting]);
  useEffect(
    () => () => {
      if (image.startsWith('blob:')) URL.revokeObjectURL(image);
    },
    [image],
  );
  useEffect(() => () => worker.current?.terminate(), []);
  function preview(value) {
    worker.current?.terminate();
    worker.current = null;
    wait(false);
    set(value ? 'data:image/png;base64,' + value : '');
  }
  function paste(event) {
    const files = Array.from((event.clipboardData ?? event.dataTransfer).files);
    const pictures = files.filter((file) => file.type.startsWith('image/'));
    if (!pictures.length) return;
    event.preventDefault();
    if (pictures.length > 1) return notice('每条消息可附一张图片，请单独添加');
    if (event.type === 'drop' && files.length !== pictures.length)
      return notice('请单独拖入图片，其他文件可通过「添加附件」选择');
    pasteFile(pictures[0]);
  }
  function pasteFile(file, onFailure) {
    if (image) return notice('请先移除已有图片');
    if (busy || approval || pasting) return notice('请等待当前操作完成');
    if (file.size > 20 * 1024 * 1024) return notice('图片超过 20 MiB，请先缩小');
    notice('');
    wait(true);
    if (file.type !== 'fileImage') set(URL.createObjectURL(file));
    const url = URL.createObjectURL(
      new Blob(['(' + convert.toString() + ')()'], { type: 'application/javascript' }),
    );
    const failed = () => {
      onFailure?.();
      preview('');
      notice('无法处理图片，请重新截图');
    };
    try {
      const job = new Worker(url);
      worker.current = job;
      job.onerror = failed;
      job.onmessage = ({ data }) => {
        if (worker.current !== job) return;
        job.terminate();
        worker.current = null;
        const now = active.current;
        if (!data || now.task !== task || now.busy || now.approval) return failed();
        // The transcript outlives the composer and its revocable object URL.
        set('data:image/png;base64,' + data);
        if (window.chrome?.webview) post('paste', data, { generation: file.generation });
        else wait(false);
      };
      job.postMessage(file);
    } catch {
      failed();
    } finally {
      URL.revokeObjectURL(url);
    }
  }
  return { image, preview, pasting, paste, pasteFile, wait, active };
}
