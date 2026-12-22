// Replaces text and images on the user's own sites, and lets them pick an image to replace.
// Runs in the page before it draws anything. `__SITES__`, `__KEY__` are filled in by Rust.
(() => {
  if (window.top !== window) return;
  const SLOT = Symbol.for('browser.swap');
  const site = __SITES__.find((s) =>
    (location.hostname === s.host || location.hostname.endsWith('.' + s.host)) && (location.port || '') === s.port);
  if (!site) return;
  if (window[SLOT]) return window[SLOT].update(site);

  let texts = [];
  let images = new Map();
  const written = new WeakMap(); // node -> what we last put there, so our own edits don't loop
  const swapped = new WeakMap(); // element -> the original image it stood for
  const ATTRIBUTES = ['title', 'alt', 'placeholder', 'aria-label'];
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEXTAREA', 'TEMPLATE']);

  // --- Text ---

  const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  function newText(text) {
    let out = text;
    for (const [pattern, replacement] of texts) out = out.replace(pattern, () => replacement);
    return out;
  }
  function doText(node) {
    if (!texts.length || node.data === written.get(node)) return;
    if (SKIP.has(node.parentNode?.nodeName)) return;
    const next = newText(node.data);
    if (next === node.data) return;
    written.set(node, next);
    node.data = next;
  }
  function doAttributes(el) {
    if (!texts.length) return;
    const names = el.nodeName === 'INPUT' && /^(button|submit|reset)$/.test(el.type) ? [...ATTRIBUTES, 'value'] : ATTRIBUTES;
    for (const name of names) {
      const value = el.getAttribute(name);
      if (!value) continue;
      const done = written.get(el) ?? {};
      if (done[name] === value) continue;
      const next = newText(value);
      if (next === value) continue;
      written.set(el, { ...done, [name]: next });
      el.setAttribute(name, next);
    }
  }

  // --- Images ---

  function hash(text) {
    let h = 5381;
    for (let i = 0; i < text.length; i++) h = ((h * 33) ^ text.charCodeAt(i)) >>> 0;
    return h.toString(36) + '-' + text.length.toString(36);
  }
  // The same picture is often served at several sizes, so ignore what only changes the size.
  const VOLATILE = /^(w|h|q|v|width|height|quality|dpr|fm|fit|auto|token|signature|expires|x-amz-.*)$/i;
  function urlKey(address) {
    if (!address) return null;
    if (address.startsWith('data:')) return 'data:' + hash(address);
    let url;
    try { url = new URL(address, document.baseURI); } catch { return null; }
    if (!/^https?:$/.test(url.protocol)) return null;
    for (const name of [...url.searchParams.keys()]) if (VOLATILE.test(name)) url.searchParams.delete(name);
    const ours = url.hostname === site.host || url.hostname.endsWith('.' + site.host);
    return 'url:' + (ours ? '' : url.host) + url.pathname + url.search;
  }
  function svgKey(svg) {
    const parts = [svg.getAttribute('viewBox') ?? ''];
    for (const el of svg.querySelectorAll('*')) {
      if (el.hasAttribute('data-swapped')) continue;
      parts.push(el.nodeName, el.getAttribute('d') ?? '', el.getAttribute('href') ?? el.getAttribute('xlink:href') ?? '',
        el.getAttribute('points') ?? '', el.nodeName === 'text' ? el.textContent : '');
    }
    return 'svg:' + hash(parts.join('|'));
  }
  const backgroundUrl = (el) => getComputedStyle(el).backgroundImage.match(/url\("?(.*?)"?\)/)?.[1];

  // Wrapped to the original's exact size, so the page around it does not move.
  const wrap = (s) => 'data:image/svg+xml,' + encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${s.w}" height="${s.h}" viewBox="0 0 ${s.w} ${s.h}"><image width="${s.w}" height="${s.h}" href="${s.image}"/></svg>`);

  function describe(el) {
    if (swapped.has(el)) return swapped.get(el);
    const box = el.getBoundingClientRect();
    const size = (w, h) => ({ w: Math.max(1, Math.round(w || box.width)), h: Math.max(1, Math.round(h || box.height)) });
    if (el instanceof HTMLImageElement) {
      const key = urlKey(el.getAttribute('src') || el.currentSrc);
      return key && { kind: 'img', key, ...size(el.naturalWidth, el.naturalHeight) };
    }
    if (el instanceof SVGSVGElement) return { kind: 'svg', key: svgKey(el), ...size() };
    const key = urlKey(backgroundUrl(el));
    return key && { kind: 'background', key, ...size() };
  }
  function doImage(el) {
    if (el instanceof HTMLImageElement) {
      const src = el.getAttribute('src');
      if (src && src === written.get(el)?.src) return;
      const swap = images.get(urlKey(src || el.currentSrc));
      if (!swap) return;
      swapped.set(el, { kind: 'img', key: swap.key, w: swap.w, h: swap.h });
      const next = wrap(swap);
      written.set(el, { ...written.get(el), src: next });
      el.removeAttribute('srcset');
      if (el.parentNode?.nodeName === 'PICTURE') for (const s of el.parentNode.querySelectorAll('source')) s.remove();
      el.src = next;
    } else if (el instanceof SVGSVGElement) {
      if (!hasSvg || el.parentNode?.closest?.('svg')) return;
      const before = swapped.get(el);
      const swap = images.get(before?.key) ?? images.get(svgKey(el));
      if (!swap) return;
      swapped.set(el, { kind: 'svg', key: swap.key, w: swap.w, h: swap.h });
      // Hide rather than remove: frameworks expect their own nodes to stay put.
      for (const child of el.children) if (!child.hasAttribute('data-swapped')) child.style.setProperty('display', 'none', 'important');
      let image = el.querySelector(':scope > [data-swapped]');
      if (!image) {
        image = document.createElementNS('http://www.w3.org/2000/svg', 'image');
        image.setAttribute('data-swapped', '');
        const view = el.viewBox.baseVal;
        const [x, y, w, h] = view?.width ? [view.x, view.y, view.width, view.height] : [0, 0, swap.w, swap.h];
        for (const [name, value] of Object.entries({ x, y, width: w, height: h })) image.setAttribute(name, value);
        el.append(image);
      }
      if (image.getAttribute('href') !== swap.image) image.setAttribute('href', swap.image);
    }
  }
  function doBackground(el) {
    if (!hasBackground || !el.isConnected) return;
    const before = swapped.get(el);
    if (before && before.kind !== 'background') return; // an <img> or <svg> we already handled
    const swap = images.get(before?.key ?? urlKey(backgroundUrl(el)));
    if (!swap) return;
    const next = `url("${wrap(swap)}")`;
    if (written.get(el)?.background === next && el.style.backgroundImage) return;
    swapped.set(el, { kind: 'background', key: swap.key, w: swap.w, h: swap.h });
    written.set(el, { ...written.get(el), background: next });
    el.style.setProperty('background-image', next, 'important');
  }

  // --- Watching the page ---

  let hasSvg = false;
  let hasBackground = false;
  const roots = new WeakSet();

  function visit(root) {
    if (root.nodeType === Node.TEXT_NODE) return doText(root);
    if (root.nodeType !== Node.ELEMENT_NODE && root.nodeType !== Node.DOCUMENT_NODE && root.nodeType !== Node.DOCUMENT_FRAGMENT_NODE) return;
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
    for (let node = walker.currentNode; node; node = walker.nextNode()) {
      if (node.nodeType === Node.TEXT_NODE) doText(node);
      else if (node.nodeType === Node.ELEMENT_NODE) visitElement(node);
    }
  }
  function visitElement(el) {
    doAttributes(el);
    if (el instanceof HTMLImageElement || el instanceof SVGSVGElement) doImage(el);
    if (hasBackground) doBackground(el);
    if (el.shadowRoot) watch(el.shadowRoot);
  }
  const observer = new MutationObserver((changes) => {
    for (const { type, target, addedNodes } of changes) {
      if (type === 'characterData') doText(target);
      else if (type === 'attributes') visitElement(target);
      else {
        addedNodes.forEach(visit);
        const svg = hasSvg && target.nodeType === Node.ELEMENT_NODE && target.closest('svg');
        if (svg) doImage(svg);
      }
    }
  });
  function watch(root) {
    if (!roots.has(root)) {
      roots.add(root);
      observer.observe(root, {
        subtree: true, childList: true, characterData: true, attributes: true,
        attributeFilter: [...ATTRIBUTES, 'value', 'src', 'srcset', 'class', 'style'],
      });
    }
    visit(root);
  }

  const api = {
    update(next) {
      texts = next.texts.filter((t) => t.find)
        .sort((a, b) => b.find.length - a.find.length)
        .map((t) => [new RegExp(escape(t.find), 'gi'), t.replace]);
      images = new Map(next.images.map((i) => [i.key, i]));
      hasSvg = next.images.some((i) => i.key.startsWith('svg:'));
      hasBackground = next.images.some((i) => !i.key.startsWith('svg:')); // the same file may be used both ways
      watch(document);
    },
    pick: startPicking,
    take() { const result = picked; picked = null; return result; },
  };
  Object.defineProperty(window, SLOT, { value: api });
  api.update(site);

  // Backgrounds depend on stylesheets, which arrive after the elements do.
  (function settle() {
    if (hasBackground) visit(document);
    if (document.readyState !== 'complete') requestAnimationFrame(settle);
  })();
  addEventListener('load', () => visit(document));

  // --- Picking an image (F12) ---

  let picked = null;
  let stopPicking = null;

  function imageAt(x, y, host) {
    const isImage = (el) => el instanceof HTMLImageElement || (el instanceof SVGElement && el.ownerSVGElement === null);
    const outer = (el) => { while (el.ownerSVGElement) el = el.ownerSVGElement; return el; };
    let root = document;
    const stack = [];
    for (;;) { // look inside open shadow roots too
      const found = root.elementsFromPoint(x, y).filter((el) => el !== host);
      stack.unshift(...found);
      const inner = found[0]?.shadowRoot;
      if (!inner || inner === root) break;
      root = inner;
    }
    for (const raw of stack) {
      const el = raw instanceof SVGElement ? outer(raw) : raw;
      if ((isImage(el) || backgroundUrl(el)) && describe(el)) return el;
    }
    // Images that ignore the mouse don't show up above.
    return [...document.querySelectorAll('img, svg')].find((el) => {
      const r = el.getBoundingClientRect();
      return r.width && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom && describe(el);
    });
  }

  async function readImage(file) {
    if (file.type === 'image/svg+xml') {
      if (file.size > 1e6) throw new Error();
      const reader = new FileReader();
      reader.readAsDataURL(file);
      await new Promise((done, fail) => { reader.onload = done; reader.onerror = fail; });
      return reader.result;
    }
    const bitmap = await createImageBitmap(file);
    const scale = Math.min(1, 1024 / Math.max(bitmap.width, bitmap.height));
    const canvas = document.createElement('canvas');
    canvas.width = Math.max(1, Math.round(bitmap.width * scale));
    canvas.height = Math.max(1, Math.round(bitmap.height * scale));
    canvas.getContext('2d').drawImage(bitmap, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL('image/webp', 0.92); // falls back to PNG where WebP is missing
  }

  function startPicking() {
    if (stopPicking) return stopPicking(); // F12 again switches it off
    const make = (tag, css, parent) => {
      const el = document.createElement(tag);
      el.style.cssText = css;
      parent.append(el);
      return el;
    };
    const host = make('div', 'all:initial;position:fixed;inset:0;width:100%;height:100%;margin:0;padding:0;border:0;background:none;z-index:2147483647;cursor:crosshair;touch-action:manipulation', document.documentElement);
    const shadow = host.attachShadow({ mode: 'closed' });
    // The browser's top layer keeps it above open dialogs.
    if (host.showPopover) { host.popover = 'manual'; host.showPopover(); }
    const box = make('div', 'position:fixed;display:none;box-sizing:border-box;border:2px solid #3b82f6;background:#3b82f633;border-radius:3px;pointer-events:none', shadow);
    const bar = make('div', 'position:fixed;left:50%;bottom:24px;transform:translateX(-50%);display:flex;align-items:center;gap:14px;max-width:calc(100% - 32px);box-sizing:border-box;padding:8px 8px 8px 18px;border-radius:999px;background:#17191e;color:#eceef2;font:14px/1.4 system-ui,sans-serif;box-shadow:0 6px 28px #0006;cursor:default', shadow);
    const label = make('span', '', bar);
    const say = (text) => { label.textContent = text; };
    say('Choose the image to replace');
    const cancel = make('button', 'all:unset;box-sizing:border-box;padding:8px 14px;border-radius:999px;background:#ffffff1f;color:#fff;font:inherit;cursor:pointer', bar);
    cancel.textContent = 'Cancel';
    const input = make('input', 'display:none', shadow);
    input.type = 'file';
    input.accept = 'image/*';

    let target = null;
    const show = (el) => {
      box.style.display = el ? 'block' : 'none';
      if (!el) return;
      const r = el.getBoundingClientRect();
      Object.assign(box.style, { left: r.left - 3 + 'px', top: r.top - 3 + 'px', width: r.width + 6 + 'px', height: r.height + 6 + 'px' });
    };
    const onKey = (e) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopImmediatePropagation();
      stopPicking();
    };
    addEventListener('keydown', onKey, true);
    stopPicking = () => { removeEventListener('keydown', onKey, true); host.remove(); stopPicking = null; };

    host.onpointermove = (e) => show(imageAt(e.clientX, e.clientY, host));
    host.onwheel = () => show(null);
    bar.onclick = (e) => e.stopPropagation();
    cancel.onclick = () => stopPicking();
    host.onclick = (e) => {
      if (e.target !== host) return;
      target = imageAt(e.clientX, e.clientY, host);
      show(target);
      if (!target) return say("There's no image there. Try another spot");
      input.click();
    };
    input.onclick = (e) => e.stopPropagation();
    input.onchange = async () => {
      const [file] = input.files;
      input.value = '';
      const original = target && describe(target);
      if (!file || !original) return;
      try {
        picked = { ...original, image: await readImage(file) };
      } catch {
        return say("That file can't be used. Try a PNG, JPG or SVG");
      }
      stopPicking?.();
      location.href = 'pane-key://__KEY__/picked';
    };
  }
})();
