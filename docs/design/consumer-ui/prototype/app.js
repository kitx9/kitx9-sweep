// Shared bits for the prototype pages: theme from ?theme=light|dark (default: follow the system),
// the sidebar, and links that keep the theme parameter.
(function () {
  var t = new URLSearchParams(location.search).get('theme');
  document.documentElement.className = 'th-' + (t === 'light' || t === 'dark' ? t : 'auto');
})();

var ICONS = {
  scan: '<path d="M12 3l2.2 5.6L20 11l-5.8 2.4L12 19l-2.2-5.6L4 11l5.8-2.4z"/>',
  history: '<path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3M4.9 4.9l2.1 2.1M17 17l2.1 2.1M4.9 19.1L7 17M17 7l2.1-2.1"/>'
};

function navHtml(active) {
  function item(key, href, label, stroke, cls) {
    return '<a href="' + href + '"' + (cls ? ' class="' + cls + '"' : '') + (active === key ? ' aria-current="page"' : '') + '>' +
      '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="' + stroke + '" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' +
      ICONS[key] + '</svg>' + label + '</a>';
  }
  return '<nav class="nav" aria-label="Sections">' +
    '<div class="lights" aria-hidden="true"><span style="background:#FF5F57"></span><span style="background:#FEBC2E"></span><span style="background:#28C840"></span></div>' +
    item('scan', 'smart-scan.html', 'Smart Scan', 'var(--blue)') +
    item('history', 'cleaned.html', 'History', 'var(--blue)') +
    item('settings', 'smart-scan.html', 'Settings', 'var(--gray)', 'bottom') +
    '</nav>';
}

document.addEventListener('DOMContentLoaded', function () {
  var slot = document.getElementById('nav');
  if (slot) slot.outerHTML = navHtml(slot.getAttribute('data-active'));
  if (location.search) {
    document.querySelectorAll('a[href$=".html"]').forEach(function (a) { a.href = a.getAttribute('href') + location.search; });
  }
});
