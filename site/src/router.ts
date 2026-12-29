// Path routing over the History API. The Worker serves the app shell (app.html) for every unknown
// path that does not name a file (crates/sw-worker/src/fallback.rs), so deep links load directly.
import { useEffect, useState } from 'react';

export type Page = 'home' | 'demo' | 'sign-in' | 'auth-return' | 'not-found';

export const HOME_PATH = '/';
export const DEMO_PATH = '/p/demo';
export const SIGN_IN_PATH = '/sign-in';

export function pageOf(path: string): Page {
  if (path === HOME_PATH) return 'home';
  if (path === DEMO_PATH) return 'demo';
  if (path === SIGN_IN_PATH) return 'sign-in';
  if (path === '/auth/return') return 'auth-return';
  return 'not-found';
}

export function navigate(path: string): void {
  history.pushState(null, '', path);
  dispatchEvent(new PopStateEvent('popstate'));
}

/** `initial` is given, not read: the build renders the home page where there is no location. */
export function usePage(initial: string): Page {
  const [path, setPath] = useState(initial);
  useEffect(() => {
    const on = () => setPath(location.pathname);
    addEventListener('popstate', on);
    return () => removeEventListener('popstate', on);
  }, []);
  return pageOf(path);
}
