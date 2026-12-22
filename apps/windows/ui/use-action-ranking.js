import { useEffect, useMemo, useState } from 'react';
import { post, query } from './bridge';
import { recommend } from './quick-actions';

function parseOrder(text) {
  try {
    const ids = JSON.parse(text.trim().replace(/^\x60\x60\x60(?:json)?\s*|\x60\x60\x60$/gi, ''));
    return Array.isArray(ids)
      ? [...new Set(ids.filter((id) => typeof id === 'string'))].slice(0, 3)
      : [];
  } catch {
    return [];
  }
}

export function useActionRanking({ image, material, revision, config, blocked }) {
  const picture = !!image;
  const text = picture ? '' : material?.text || '';
  const local = useMemo(() => (picture || text ? recommend(text, picture) : []), [text, picture]);
  const [ranking, setRanking] = useState(null);
  const match =
    ranking?.config === config &&
    ranking?.revision === revision &&
    ranking?.text === text &&
    ranking?.picture === picture;
  useEffect(() => {
    if (!config || blocked || revision === null || match || (!picture && !text.trim())) return;
    let cancel;
    const timer = setTimeout(() => {
      cancel = query(
        'recommend',
        Array.from(text.slice(0, 3200)).slice(0, 1600).join(''),
        ({ info, error }) => {
          setRanking({ config, revision, text, picture, ids: error ? [] : parseOrder(info || '') });
        },
        undefined,
        { config, revision, picture },
      );
    }, 450);
    return () => {
      clearTimeout(timer);
      if (cancel) {
        cancel();
        post('stopRecommend');
      }
    };
  }, [config, blocked, revision, text, picture, match]);
  if (!match || !config) return local;
  // Look up IDs in the available action list. Model output never supplies executable commands.
  const promoted = ranking.ids.map((id) => local.find(([key]) => key === id)).filter(Boolean);
  return [...promoted, ...local.filter((row) => !promoted.includes(row))];
}
