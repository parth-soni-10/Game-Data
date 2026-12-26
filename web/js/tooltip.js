// One small site-wide tooltip for elements with a data-tooltip attribute.
// It shows at once on hover and on keyboard focus, stays attached to the
// element while scrolling or resizing, closes on Escape, and never steals a
// click because it ignores pointer events. The fade lasts 160 ms and is off
// when the visitor asks for reduced motion. The tooltip is position: fixed,
// so it causes zero layout shift.
(() => {
  'use strict';

  const ATTRIBUTE = 'data-tooltip';
  const TIP_ID = 'gh-tooltip';
  const DURATION_MS = 160;
  const GAP = 8;
  let tip = null;
  let activeTarget = null;
  let previousDescribedBy = null;
  let initialized = false;

  function hasAttribute(node) {
    if (!node || typeof node.getAttribute !== 'function') return false;
    if (typeof node.hasAttribute === 'function') return node.hasAttribute(ATTRIBUTE);
    return node.getAttribute(ATTRIBUTE) != null;
  }

  function targetFrom(node) {
    let current = node;
    while (current && current !== document) {
      if ((current.nodeType === undefined || current.nodeType === 1) && hasAttribute(current)) return current;
      current = current.parentNode || current.parentElement || null;
    }
    return null;
  }

  function ensureTip() {
    if (tip) return tip;
    tip = document.createElement('div');
    tip.id = TIP_ID;
    tip.className = 'gh-tooltip';
    tip.setAttribute('role', 'tooltip');
    tip.setAttribute('aria-hidden', 'true');
    if (document.body && typeof document.body.appendChild === 'function') document.body.appendChild(tip);
    return tip;
  }

  function position() {
    if (!tip || !activeTarget) return;
    if (activeTarget.isConnected === false) {
      hide();
      return;
    }
    if (typeof activeTarget.getBoundingClientRect !== 'function') return;
    const rect = activeTarget.getBoundingClientRect();
    if (!rect) return;
    const width = Number(tip.offsetWidth) || 0;
    const height = Number(tip.offsetHeight) || 0;
    const viewportW = Number(window.innerWidth) || Number(document.documentElement && document.documentElement.clientWidth) || 0;
    const viewportH = Number(window.innerHeight) || Number(document.documentElement && document.documentElement.clientHeight) || 0;
    let left = rect.left + rect.width / 2 - width / 2;
    let top = rect.top - height - GAP;
    if (top < GAP) top = rect.bottom + GAP;
    if (viewportW > 0) left = Math.max(GAP, Math.min(left, viewportW - width - GAP));
    if (viewportH > 0) top = Math.max(GAP, Math.min(top, viewportH - height - GAP));
    if (!tip.style) return;
    tip.style.left = `${Math.round(left)}px`;
    tip.style.top = `${Math.round(top)}px`;
  }

  function restoreTarget() {
    if (!activeTarget) return;
    if (previousDescribedBy) activeTarget.setAttribute('aria-describedby', previousDescribedBy);
    else if (typeof activeTarget.removeAttribute === 'function') activeTarget.removeAttribute('aria-describedby');
    activeTarget = null;
    previousDescribedBy = null;
  }

  function show(target, text) {
    const value = String(text == null ? '' : text).trim();
    if (!target || !value) return;
    if (activeTarget && activeTarget !== target) restoreTarget();
    const el = ensureTip();
    if (!activeTarget) {
      const current = target.getAttribute('aria-describedby') || '';
      const ids = current.split(/\s+/).filter(Boolean);
      previousDescribedBy = ids.includes(TIP_ID) ? current : current;
      if (!ids.includes(TIP_ID)) {
        target.setAttribute('aria-describedby', current ? `${current} ${TIP_ID}` : TIP_ID);
      }
    }
    activeTarget = target;
    el.textContent = value;
    el.setAttribute('aria-hidden', 'false');
    if (el.classList) el.classList.add('is-visible');
    position();
  }

  function hide() {
    if (!tip && !activeTarget) return;
    restoreTarget();
    if (tip) {
      tip.setAttribute('aria-hidden', 'true');
      if (tip.classList) tip.classList.remove('is-visible');
    }
  }

  function onPointerOver(event) {
    const target = targetFrom(event && event.target);
    if (!target) return;
    if (targetFrom(event && event.relatedTarget) === target) return;
    show(target, target.getAttribute(ATTRIBUTE));
  }

  function onPointerOut(event) {
    if (!activeTarget) return;
    if (targetFrom(event && event.target) !== activeTarget) return;
    if (targetFrom(event && event.relatedTarget) === activeTarget) return;
    hide();
  }

  function onFocusIn(event) {
    const target = targetFrom(event && event.target);
    if (target) show(target, target.getAttribute(ATTRIBUTE));
  }

  function onFocusOut(event) {
    if (!activeTarget) return;
    if (targetFrom(event && event.target) !== activeTarget) return;
    if (targetFrom(event && event.relatedTarget) === activeTarget) return;
    hide();
  }

  function onKeyDown(event) {
    if (event && event.key === 'Escape' && activeTarget) hide();
  }

  function onViewportChange() {
    if (activeTarget) position();
  }

  function init() {
    if (initialized || typeof document.addEventListener !== 'function') return;
    initialized = true;
    document.addEventListener('pointerover', onPointerOver);
    document.addEventListener('pointerout', onPointerOut);
    document.addEventListener('mouseover', onPointerOver);
    document.addEventListener('mouseout', onPointerOut);
    document.addEventListener('focusin', onFocusIn);
    document.addEventListener('focusout', onFocusOut);
    document.addEventListener('keydown', onKeyDown);
    document.addEventListener('scroll', onViewportChange, true);
    if (typeof window.addEventListener === 'function') window.addEventListener('resize', onViewportChange);
  }

  window.GHTooltip = {
    init,
    show,
    hide,
    position,
    duration: DURATION_MS,
    attribute: ATTRIBUTE,
    get visible() { return Boolean(activeTarget); },
    // Created lazily on first show; the getter keeps the element available
    // for callers and tests that ask for it directly.
    get tip() { return tip || ensureTip(); },
  };

  if (document.readyState === 'loading' && typeof document.addEventListener === 'function') {
    document.addEventListener('DOMContentLoaded', init, { once: true });
  } else {
    init();
  }
})();
