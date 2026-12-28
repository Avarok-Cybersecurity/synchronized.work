import type { MouseEvent, ReactNode } from 'react';
import { navigate, DEMO_PATH, HOME_PATH, SIGN_IN_PATH } from './router';
import { switchTheme } from './theme';
import { Icon } from './look/Icon';
import { Landscape } from './look/Landscape';
import { REPOSITORY } from './home/content';

export function Link({ to, children, className }: { to: string; children: ReactNode; className?: string }) {
  const onClick = (e: MouseEvent<HTMLAnchorElement>) => {
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
    e.preventDefault();
    navigate(to);
    scrollTo({ top: 0 });
  };
  return (
    <a href={to} onClick={onClick} className={className}>
      {children}
    </a>
  );
}

export function Header() {
  return (
    <header className="topnav wrap glass glass-strong">
      <Link to={HOME_PATH} className="brand">
        <img src="/favicon.svg" alt="" width="28" height="28" />
        synchronized.work
      </Link>
      <nav aria-label="Main">
        <ul className="nav-links">
          <li>
            <a href="/#start">Start</a>
          </li>
          <li>
            <a href="/#does">What it does</a>
          </li>
          <li>
            <a href="/#protected">Protection</a>
          </li>
        </ul>
      </nav>
      <button type="button" className="btn btn-round needs-script" onClick={switchTheme}>
        <Icon name="sun" />
        <span className="sr-only">Switch between light and dark</span>
      </button>
      <a href="/#start" className="btn btn-primary">
        Get started
      </a>
    </header>
  );
}

export function Footer() {
  return (
    <footer className="site-footer scene">
      <Landscape shore={false} />
      <div className="wrap footer-inner glass glass-strong">
        <p>
          <b>synchronized.work</b> · open source, by <a href="https://avarok.net">Avarok Cybersecurity</a>
        </p>
        <ul className="footer-links">
          <li>
            <a href={REPOSITORY}>Source</a>
          </li>
          <li>
            <a href={`${REPOSITORY}#licence`}>Licence</a>
          </li>
          <li>
            <Link to={DEMO_PATH}>Demo</Link>
          </li>
          <li>
            <Link to={SIGN_IN_PATH}>Sign in</Link>
          </li>
        </ul>
      </div>
    </footer>
  );
}
