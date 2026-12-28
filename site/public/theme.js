// The person's stored theme (src/theme.ts writes it), set before the first paint. A classic script
// in a file of its own: a module runs too late, and the CSP allows nothing inline.
try {
  const theme = localStorage.getItem('sw.theme');
  if (theme === 'light' || theme === 'dark') document.documentElement.setAttribute('data-theme', theme);
} catch {
  // Unreadable storage means "follow the system".
}
