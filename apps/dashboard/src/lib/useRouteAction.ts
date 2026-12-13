import { useLayoutEffect, useRef } from 'react';
import { repoIdFromHash } from './routes';
import { useKranzStore } from './store';

/** Keep a mutation, token retries and completion on the originating route.
 * Changing the selected record cancels the wait too. The server may already
 * have accepted a POST, so guard even successful responses with current(). */
export function useRouteAction(recordId?: string) {
  const repoId = useKranzStore((s) => s.repoId);
  const pending = useRef<AbortController | null>(null);
  useLayoutEffect(
    () => () => {
      pending.current?.abort();
      pending.current = null;
    },
    [repoId, recordId],
  );

  return () => {
    const route = window.location.hash;
    if (repoIdFromHash(route) !== repoId || pending.current) return null;
    const controller = new AbortController();
    pending.current = controller;
    const cancel = () => controller.abort();
    window.addEventListener('hashchange', cancel, { signal: controller.signal });
    return {
      scope: { repoId, signal: controller.signal },
      current: () => !controller.signal.aborted && route === window.location.hash,
      finish: () => {
        window.removeEventListener('hashchange', cancel);
        if (pending.current === controller) {
          pending.current = null;
        }
      },
    };
  };
}
