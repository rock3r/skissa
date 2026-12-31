(() => {
  const darkQuery = matchMedia('(prefers-color-scheme: dark)');
  let theme;
  try { theme = localStorage.getItem('skissa-theme'); } catch {}
  function applyTheme() {
    const dark = theme ? theme === 'dark' : darkQuery.matches;
    document.documentElement.dataset.theme = dark ? 'dark' : 'light';
    const meta = document.querySelector('meta[name=theme-color]');
    if (meta) meta.content = dark ? '#211737' : '#e8dfff';
  }
  applyTheme();
  darkQuery.addEventListener('change', applyTheme);
  window.__skissaTheme = {
    toggle() {
      theme = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
      applyTheme();
      try { localStorage.setItem('skissa-theme', theme); } catch {}
    },
  };
})();
