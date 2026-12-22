// Appearance choices. Kept on this device, and only ever holds display addresses.
const look = Object.assign({ theme: 'dark', scene: 'dusk', photo: null, labels: false, shortcuts: [] }, (() => {
  try { return JSON.parse(localStorage.getItem('look')) ?? {}; } catch { return {}; }
})());

const systemDark = matchMedia('(prefers-color-scheme: dark)');

function applyLook() {
  const dark = look.theme === 'system' ? systemDark.matches : look.theme === 'dark';
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
}

/** Returns false if the device has no room left (a very large photo). */
function saveLook(change) {
  const before = { ...look };
  Object.assign(look, change);
  try {
    localStorage.setItem('look', JSON.stringify(look));
  } catch {
    Object.assign(look, before);
    return false;
  }
  applyLook();
  return true;
}

systemDark.addEventListener('change', applyLook);
applyLook(); // before first paint, so there is no flash of the wrong theme
