import { Suspense, lazy, useEffect, useRef } from 'react';
import brand from '../brand/brand.json';
import { siteTitle } from '../vite/head.mjs';
import { usePage } from './router';
import { Header, Footer } from './Chrome';
import { Home } from './home/Home';

// The home page is whole in the first load; what needs the wasm core or React Flow comes when asked for.
const ProjectPage = lazy(() => import('./view/ProjectPage').then((m) => ({ default: m.ProjectPage })));
const SignInPage = lazy(() => import('./signin/SignInPage').then((m) => ({ default: m.SignInPage })));
const AuthReturn = lazy(() => import('./signin/AuthReturn').then((m) => ({ default: m.AuthReturn })));

const TITLES = {
  home: siteTitle(brand),
  demo: 'Demo project — synchronized.work',
  'sign-in': 'Sign in — synchronized.work',
  'auth-return': 'Signing in — synchronized.work',
  'not-found': 'Not found — synchronized.work',
} as const;

export function App({ path }: { path: string }) {
  const page = usePage(path);
  const main = useRef<HTMLElement>(null);
  const first = useRef(true);
  useEffect(() => {
    document.title = TITLES[page];
    // Move focus to the new page's content on navigation (never on first load).
    if (first.current) first.current = false;
    else main.current?.focus();
  }, [page]);
  return (
    <>
      <a className="skip" href="#main">Skip to content</a>
      <Header />
      <main id="main" ref={main} tabIndex={-1}>
        {page === 'home' && <Home />}
        {page === 'demo' && (
          <Suspense fallback={<p className="wrap page-pad" role="status">Loading the project view…</p>}>
            <ProjectPage />
          </Suspense>
        )}
        {(page === 'sign-in' || page === 'auth-return') && (
          <Suspense fallback={<p className="wrap page-pad" role="status">Loading…</p>}>
            {page === 'sign-in' ? <SignInPage /> : <AuthReturn />}
          </Suspense>
        )}
        {page === 'not-found' && (
          <section className="wrap page-pad">
            <h1>Not found</h1>
            <p>There is no page at this address.</p>
          </section>
        )}
      </main>
      <Footer />
    </>
  );
}
