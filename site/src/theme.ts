// Light or dark. The system's choice until the person makes one; only that choice is stored, and
// public/theme.js puts it on the page before the first paint.
const KEY = 'sw.theme';

function shown(): 'light' | 'dark' {
  const set = document.documentElement.getAttribute('data-theme');
  if (set === 'light' || set === 'dark') return set;
  return matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

export function switchTheme(): void {
  const next = shown() === 'dark' ? 'light' : 'dark';
  document.documentElement.setAttribute('data-theme', next);
  try {
    localStorage.setItem(KEY, next);
  } catch {
    // The choice still applies to this page.
  }
}
