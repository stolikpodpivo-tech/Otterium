/* Applies the saved theme before the page paints (no dark/light flash). */
(() => {
  let theme = 'dark';
  try { theme = JSON.parse(localStorage.getItem('ot.theme')) === 'light' ? 'light' : 'dark'; } catch {}
  document.documentElement.dataset.theme = theme;
})();
