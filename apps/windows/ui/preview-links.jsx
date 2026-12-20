import { useContext } from 'react';
import Linkify from 'linkify-react';
import { PreviewContext, website } from './preview-files';
export function ChatLink({ href, children }) {
  const preview = useContext(PreviewContext);
  const item = website(href);
  if (!item || !preview) return <span>{children}</span>;
  const label =
    Array.isArray(children) && children.every((child) => typeof child === 'string')
      ? children.join('')
      : children;
  const bare = typeof label === 'string' && /^(https?:\/\/|www\.)/i.test(label);
  if (!bare && typeof label === 'string' && label.trim()) item.name = label;
  return (
    <button
      type="button"
      className="inline cursor-pointer text-left font-medium text-ring underline-offset-2 hover:underline"
      title={item.url}
      onClick={() => preview.open(item)}
    >
      {bare || !children ? item.name : children}
    </button>
  );
}

const options = {
  defaultProtocol: 'https',
  render: ({ attributes, content }) => <ChatLink href={attributes.href}>{content}</ChatLink>,
};
export function LinkedText({ children }) {
  return <Linkify options={options}>{children}</Linkify>;
}
