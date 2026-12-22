const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

let view = { tabs: [], active: 0 };
let settings = { masking: true, rules: [], search: '' };
let inSettings = false;
let shownTab = null;

const current = () => view.tabs.find((t) => t.id === view.active);
const run = (command, args) => invoke(command, args).catch((e) => notice(String(e)));
const icon = (name) => {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.appendChild(document.createElementNS(svg.namespaceURI, 'use')).setAttribute('href', `#${name}`);
  return svg;
};

// Like other browsers: no "https://" until you click into the address.
function pretty(address) {
  const [, host, rest] = address.match(/^(?:https:\/\/)?(http:\/\/[^/?#]*|[^/?#]*)(.*)$/s) ?? [null, address, ''];
  const bold = document.createElement('b');
  bold.textContent = host;
  return [bold, rest];
}

function layout() {
  run('ui_layout', { top: $('bar').getBoundingClientRect().height, overlay: inSettings });
}

const missingIcons = new Set();

function tabElement(t) {
  const el = document.createElement('div');
  el.role = 'tab';
  el.title = t.title;
  el.onpointerdown = (e) => {
    if (e.button === 1) { e.preventDefault(); run('tab_close', { id: t.id }); }
  };
  el.onclick = () => { closeSettings(); run('tab_select', { id: t.id }); };

  let mark;
  if (t.loading) {
    mark = document.createElement('div');
    mark.className = 'spinner';
  } else if (t.icon && !missingIcons.has(t.icon)) {
    mark = document.createElement('img');
    mark.alt = '';
    mark.referrerPolicy = 'no-referrer';
    mark.onerror = () => { missingIcons.add(t.icon); mark.replaceWith(icon('globe')); };
    mark.src = t.icon;
  } else {
    mark = icon('globe');
  }
  const name = document.createElement('span');
  name.className = 'name';
  name.textContent = t.title;
  const close = document.createElement('button');
  close.className = 'close';
  close.ariaLabel = `Close ${t.title}`;
  close.append(icon('stop'));
  close.onclick = (e) => { e.stopPropagation(); run('tab_close', { id: t.id }); };
  el.append(mark, name, close);
  return el;
}

function render() {
  const tab = current();
  if (!tab) return;

  // Reuse unchanged tabs, so icons aren't fetched again on every update.
  const kept = new Map([...$('tabs').children].map((el) => [el.dataset.key, el]));
  $('tabs').replaceChildren(...view.tabs.map((t) => {
    const key = JSON.stringify([t.id, t.title, t.icon, t.loading]);
    const el = kept.get(key) ?? tabElement(t);
    el.dataset.key = key;
    el.className = t.id === view.active ? 'tab active' : 'tab';
    el.ariaSelected = t.id === view.active;
    return el;
  }));

  const switched = shownTab !== tab.id;
  shownTab = tab.id;
  if (switched) $('panel').hidden = true;

  // Don't overwrite what is being typed.
  if (switched || document.activeElement !== $('address')) $('address').value = tab.address;
  $('pretty').replaceChildren(...pretty(tab.address));
  $('go-back').disabled = !tab.can_back;
  $('go-forward').disabled = !tab.can_forward;
  $('refresh').disabled = !tab.address;
  $('refresh').ariaLabel = tab.loading ? 'Stop' : 'Reload';
  $('refresh').querySelector('use').setAttribute('href', tab.loading ? '#stop' : '#reload');

  $('pick-image').hidden = !tab.own || inSettings;
  $('star-page').hidden = !tab.address;
  $('star-page').ariaPressed = look.shortcuts.some((s) => s.address === tab.address);
  $('start').hidden = inSettings || !!tab.address;
  $('settings-page').hidden = !inSettings;
  if (switched && !tab.address && !inSettings) $('address').focus();
}

function tile(name, address, image) {
  const button = document.createElement('button');
  button.title = address;
  const mark = document.createElement('i');
  const letter = () => { mark.textContent = [...name][0] ?? '?'; };
  if (image) {
    const img = document.createElement('img');
    img.alt = '';
    img.referrerPolicy = 'no-referrer';
    img.onerror = letter;
    img.src = image;
    mark.append(img);
  } else {
    letter();
  }
  const label = document.createElement('span');
  label.textContent = name;
  button.append(mark, label);
  button.onclick = () => go(address);
  return button;
}

// Shortcuts saved before a replacement was set up may still carry the real name or logo.
function cover(shortcut) {
  const host = shortcut.address.replace(/^https?:\/\//, '').split(/[/?#]/)[0];
  const rule = settings.masking && settings.rules.find((r) => host === r.alias || host.endsWith(`.${r.alias}`));
  if (!rule) return shortcut;
  let { name, icon } = shortcut;
  for (const { find, replace } of rule.texts) {
    name = name.replace(new RegExp(find.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), 'gi'), () => replace);
  }
  return { ...shortcut, name, icon: rule.images.length ? null : icon };
}

function renderShortcuts() {
  const sites = settings.rules.map(({ alias, real }) => {
    const shown = settings.masking ? alias : real.replace(/^https?:\/\//, '');
    return tile(shown, shown);
  });
  const add = tile('Add shortcut', '');
  add.title = '';
  add.firstChild.replaceChildren(icon('plus'));
  add.onclick = askShortcut;
  $('shortcuts').replaceChildren(...sites, ...look.shortcuts.map(cover).map((s) => tile(s.name, s.address, s.icon)), add);

  $('shortcut-list').replaceChildren(...look.shortcuts.map((s) => {
    const row = document.createElement('li');
    const name = document.createElement('span');
    name.textContent = cover(s).name;
    const remove = document.createElement('button');
    remove.className = 'icon';
    remove.ariaLabel = `Remove ${cover(s).name}`;
    remove.append(icon('stop'));
    remove.onclick = () => { saveLook({ shortcuts: look.shortcuts.filter((x) => x !== s) }); renderShortcuts(); render(); };
    row.append(name, remove);
    return row;
  }));
}

function addShortcut(shortcut) {
  const others = look.shortcuts.filter((s) => s.address !== shortcut.address);
  saveLook({ shortcuts: [...others, shortcut] });
  renderShortcuts();
}

function askShortcut() {
  $('shortcut-dialog').querySelector('form').reset();
  $('shortcut-dialog').returnValue = '';
  $('shortcut-dialog').showModal();
}

$('shortcut-dialog').onclose = () => {
  const address = $('shortcut-address').value.trim();
  if ($('shortcut-dialog').returnValue !== 'save' || !address) return;
  addShortcut({ name: $('shortcut-name').value.trim() || address.replace(/^https?:\/\//, ''), address });
};

$('star-page').onclick = (e) => {
  e.preventDefault(); // it sits inside the address label, which would take focus
  const tab = current();
  if (!tab?.address) return;
  if (look.shortcuts.some((s) => s.address === tab.address)) {
    saveLook({ shortcuts: look.shortcuts.filter((s) => s.address !== tab.address) });
    renderShortcuts();
    notice('Removed from shortcuts');
  } else {
    addShortcut({ name: tab.title, address: tab.address, icon: tab.icon });
    notice('Added to shortcuts');
  }
  render();
};

// Customise

function renderLook() {
  const image = look.scene === 'photo' ? `url("${look.photo}")` : look.scene === 'none' ? '' : `url("backgrounds/${look.scene}.svg")`;
  $('scene').style.backgroundImage = image;
  $('scene').classList.toggle('pictured', !!image);
  $('rail').classList.toggle('labels', look.labels);
  for (const b of document.querySelectorAll('[data-theme-is]')) b.ariaPressed = b.dataset.themeIs === look.theme;
  for (const b of document.querySelectorAll('[data-scene]')) b.ariaPressed = b.dataset.scene === look.scene;
  $('pick-photo').ariaPressed = look.scene === 'photo';
}

$('panel').onclick = (e) => {
  const { themeIs, scene } = e.target.dataset;
  if (themeIs) saveLook({ theme: themeIs });
  if (scene) saveLook({ scene, photo: null });
  if (themeIs || scene) renderLook();
};
$('pick-photo').onclick = () => $('photo').click();
$('photo').onchange = async (e) => {
  const [file] = e.target.files;
  e.target.value = '';
  if (!file) return;
  try {
    const picture = await createImageBitmap(file);
    const scale = Math.min(1, 1920 / Math.max(picture.width, picture.height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(picture.width * scale);
    canvas.height = Math.round(picture.height * scale);
    canvas.getContext('2d').drawImage(picture, 0, 0, canvas.width, canvas.height);
    if (!saveLook({ scene: 'photo', photo: canvas.toDataURL('image/jpeg', 0.82) })) throw new Error();
    renderLook();
  } catch {
    notice("That photo couldn't be used");
  }
};
const togglePanel = (open = $('panel').hidden) => { $('panel').hidden = !open; };
$('customise').onclick = () => togglePanel();
$('close-panel').onclick = () => togglePanel(false);
$('add-shortcut').onclick = askShortcut;
$('rail').onclick = (e) => {
  switch (e.target.closest('button')?.dataset.do) {
    case 'labels': saveLook({ labels: !look.labels }); renderLook(); break;
    case 'search': $('find').focus(); break;
    case 'shortcut': askShortcut(); break;
    case 'customise': togglePanel(); break;
    case 'settings': openSettings(); break;
  }
};
$('finder').onsubmit = (e) => {
  e.preventDefault();
  const input = $('find').value;
  $('find').value = '';
  if (input.trim()) go(input);
};

// Window buttons, where the app draws its own title bar (Windows)

for (const b of document.querySelectorAll('[data-frame]')) {
  b.onclick = () => run('window_action', { action: b.dataset.frame });
}
function showFrame({ custom, maximized }) {
  $('frame').hidden = !custom;
  document.body.classList.toggle('framed', custom);
  $('maximize-icon').setAttribute('href', maximized ? '#restore' : '#maximize');
}

function go(input) {
  closeSettings();
  $('address').blur();
  run('tab_go', { input });
}

let noticeTimer;
function notice(text) {
  $('notice').textContent = text;
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(() => { $('notice').textContent = ''; }, 5000);
}

// Settings

function addText(row, text = { find: '', replace: '' }) {
  const line = $('text-row').content.firstElementChild.cloneNode(true);
  line.querySelector('[name=find]').value = text.find;
  line.querySelector('[name=replace]').value = text.replace;
  if (!text.find) line.querySelector('[name=find]').type = 'text';
  line.querySelector('button').onclick = () => line.remove();
  row.querySelector('.texts').append(line);
  return line;
}

const imagesOf = new WeakMap(); // settings row -> its replaced images

function addRule(rule = { real: '', alias: '', texts: [], images: [] }) {
  const row = $('rule').content.firstElementChild.cloneNode(true);
  const real = row.querySelector('[name=real]');
  const reveal = row.querySelector('.reveal');
  real.value = rule.real.replace(/^https:\/\//, '');
  row.querySelector('[name=alias]').value = rule.alias;
  rule.texts.forEach((t) => addText(row, t));
  row.querySelector('.add-text').onclick = () => addText(row).querySelector('input').focus();

  const drawImages = () => row.querySelector('.images').replaceChildren(...imagesOf.get(row).map((image) => {
    const item = document.createElement('li');
    const picture = document.createElement('img');
    picture.src = image.image;
    picture.alt = 'Replacement image';
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.className = 'icon small';
    remove.ariaLabel = 'Bring back the original image';
    remove.title = remove.ariaLabel;
    remove.append(icon('stop'));
    remove.onclick = () => { imagesOf.set(row, imagesOf.get(row).filter((i) => i !== image)); drawImages(); };
    item.append(picture, remove);
    return item;
  }));
  imagesOf.set(row, rule.images);
  drawImages();

  // Saved names start hidden so opening Settings mid-demo gives nothing away.
  if (!rule.real) { real.type = 'text'; reveal.hidden = true; }
  reveal.onclick = () => {
    const type = real.type === 'password' ? 'text' : 'password';
    for (const input of row.querySelectorAll('[name=real], [name=find]')) input.type = type;
    reveal.textContent = type === 'password' ? 'Show' : 'Hide';
  };
  row.querySelector('.remove').onclick = () => row.remove();
  $('rules').append(row);
  return row;
}

function openSettings() {
  inSettings = true;
  $('settings-error').textContent = '';
  $('masking').checked = settings.masking;
  $('search').value = settings.search;
  $('rules').replaceChildren();
  settings.rules.forEach((r) => addRule(r));
  if (!settings.rules.length) addRule();
  render();
  layout();
}

function closeSettings() {
  if (!inSettings) return;
  inSettings = false;
  $('rules').replaceChildren();
  render();
  layout();
}

$('settings-form').onsubmit = async (e) => {
  e.preventDefault();
  const value = (row, name) => row.querySelector(`[name=${name}]`).value.trim();
  const rules = [...$('rules').children]
    .map((row) => ({
      real: value(row, 'real'),
      alias: value(row, 'alias'),
      texts: [...row.querySelectorAll('.text-row')].map((t) => ({ find: value(t, 'find'), replace: value(t, 'replace') })),
      images: imagesOf.get(row),
    }))
    .filter((r) => r.real || r.alias);
  try {
    settings = await invoke('settings_save', {
      settings: { masking: $('masking').checked, rules, search: $('search').value },
    });
    renderShortcuts();
    closeSettings();
  } catch (error) {
    $('settings-error').textContent = String(error);
  }
};
$('add-rule').onclick = () => addRule().querySelector('input').focus();
$('close-settings').onclick = closeSettings;
$('open-settings').onclick = () => (inSettings ? closeSettings() : openSettings());

// Toolbar

$('toolbar').onsubmit = (e) => { e.preventDefault(); };
$('address').onkeydown = (e) => {
  if (e.key === 'Enter' && !e.isComposing) {
    e.preventDefault();
    if (e.target.value.trim()) go(e.target.value);
  } else if (e.key === 'Escape') {
    e.stopPropagation();
    e.target.value = current()?.address ?? '';
    e.target.blur();
  }
};
$('address').onfocus = (e) => setTimeout(() => e.target.select());
$('address').onblur = (e) => { e.target.value = current()?.address ?? ''; };
$('new-tab').onclick = () => shortcut('t');
$('go-back').onclick = () => shortcut('back');
$('go-forward').onclick = () => shortcut('forward');
$('pick-image').onclick = () => shortcut('pick');
$('refresh').onclick = () => run('tab_action', { action: current()?.loading ? 'stop' : 'reload' });

function shortcut(name) {
  const at = view.tabs.findIndex((t) => t.id === view.active);
  const step = (by) => run('tab_select', { id: view.tabs.at((at + by) % view.tabs.length).id });
  switch (name) {
    case 't': closeSettings(); run('tab_new'); break;
    case 'w': run('tab_close', { id: view.active }); break;
    case 'l': window.focus(); $('address').focus(); break;
    case 'r': run('tab_action', { action: 'reload' }); break;
    case 'back': case 'forward': run('tab_action', { action: name }); break;
    case 'pick':
      if (current()?.own && !inSettings) run('pick_image');
      else notice('Open one of your own sites first');
      break;
    case 'next': step(1); break;
    case 'prev': step(-1); break;
    case 'escape': inSettings ? closeSettings() : togglePanel(false); break;
  }
}

const mac = navigator.platform.startsWith('Mac');
addEventListener('keydown', (e) => {
  const key = e.key.toLowerCase();
  let name = null;
  if ((mac ? e.metaKey : e.ctrlKey) && !e.altKey && !e.shiftKey && 'twlr'.includes(key)) name = key;
  else if (e.key === 'F5') name = 'r';
  else if (e.key === 'F12') name = 'pick';
  else if (e.ctrlKey && e.key === 'Tab') name = e.shiftKey ? 'prev' : 'next';
  else if (e.altKey && !mac && e.key === 'ArrowLeft') name = 'back';
  else if (e.altKey && !mac && e.key === 'ArrowRight') name = 'forward';
  else if (e.key === 'Escape' && !$('shortcut-dialog').open) name = 'escape';
  if (!name) return;
  e.preventDefault();
  shortcut(name);
});
addEventListener('contextmenu', (e) => { if (e.target.tagName !== 'INPUT') e.preventDefault(); });

(async () => {
  await listen('view', (e) => { view = e.payload; render(); });
  await listen('notice', (e) => notice(e.payload));
  await listen('settings', (e) => { settings = e.payload; renderShortcuts(); });
  await listen('frame', (e) => showFrame(e.payload));
  await listen('shortcut', (e) => shortcut(e.payload));
  settings = await invoke('settings_get');
  showFrame(await invoke('window_frame'));
  renderShortcuts();
  renderLook();
  new ResizeObserver(layout).observe($('bar'));
  await run('ui_ready');
})();
