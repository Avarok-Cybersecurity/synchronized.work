import { renderToString } from 'react-dom/server';
import { App } from './App';
import { HOME_PATH } from './router';

/** The home page as markup, for scripts/prerender.mjs. */
export const home = (): string => renderToString(<App path={HOME_PATH} />);
