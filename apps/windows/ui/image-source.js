// Match the original attachment limit plus the longest supported header.
const maxLength = 4 * Math.ceil((20 * 1024 * 1024) / 3) + 'data:image/webp;base64,'.length;

export function embeddedImage(src) {
  return (
    typeof src === 'string' &&
    src.length <= maxLength &&
    /^data:image\/(png|jpeg|webp);base64,/i.test(src)
  );
}
