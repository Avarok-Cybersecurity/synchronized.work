import { StrictMode } from 'react';
import { createRoot, hydrateRoot } from 'react-dom/client';
import './styles/tokens.css';
import './styles/base.css';
import './styles/home.css';
import { App } from './App';
import { registerServiceWorker } from './pwa';

const root = document.getElementById('root');
if (!root) throw new Error('the page has no #root');
const app = (
  <StrictMode>
    <App path={location.pathname} />
  </StrictMode>
);
// index.html holds the rendered home page (scripts/prerender.mjs); app.html holds nothing.
if (root.firstElementChild) hydrateRoot(root, app);
else createRoot(root).render(app);
registerServiceWorker();
