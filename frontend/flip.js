// Moving things smoothly when a list is redrawn in another order.
//
// "FLIP": note where every card is (First), let the list change however it
// changes -- re-sorted, regrouped, rebuilt from scratch -- then for each card
// that is still there find where it went (Last), put it back where it was
// with a transform (Invert) and let it slide to its new place (Play). Cards
// that are new fade and grow in. Keyed by data-key when the cards carry one
// (the instance list is rebuilt, so the elements are not the same ones), by
// the element itself otherwise.
//
//   const before = Flip.capture(root)      // before the change
//   ...change the list...
//   Flip.play(root, before)                // after it
(function () {
  if (window.Flip) return;
  const SEL = 'li[data-key], li[data-name], li.gp-box, li.gp-hidden-note';
  const keyOf = (el) => (el.dataset && el.dataset.key != null ? 'k:' + el.dataset.key
    : el.classList.contains('gp-box') ? 'g:' + el.dataset.group
      : el.classList.contains('gp-hidden-note') ? 'hidden-bar' : el);
  const reduced = () => {
    try { return window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches; } catch { return false; }
  };
  const visible = (el) => el.offsetParent !== null || getComputedStyle(el).position === 'fixed';

  function capture(root, sel = SEL) {
    const m = new Map();
    if (!root) return m;
    for (const el of root.querySelectorAll(sel)) {
      if (!visible(el)) continue;
      m.set(keyOf(el), el.getBoundingClientRect());
    }
    return m;
  }

  function play(root, before, { sel = SEL, duration = 260, appear = true } = {}) {
    if (!root || !before || reduced() || typeof Element.prototype.animate !== 'function') return;
    const easing = 'cubic-bezier(0.2, 0.8, 0.2, 1)';
    for (const el of root.querySelectorAll(sel)) {
      if (!visible(el)) continue;
      const was = before.get(keyOf(el));
      const now = el.getBoundingClientRect();
      if (was) {
        const dx = was.left - now.left, dy = was.top - now.top;
        if (Math.abs(dx) < 1 && Math.abs(dy) < 1) continue;
        // A box (a group) is not moved as a whole: its cards move on their own.
        if (el.classList.contains('gp-box') && el.querySelector('li[data-key]')) {
          el.animate([{ transform: `translateY(${dy}px)` }, { transform: 'none' }], { duration, easing });
          continue;
        }
        el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration, easing });
      } else if (appear && before.size) {
        el.animate([{ opacity: 0, transform: 'scale(0.96)' }, { opacity: 1, transform: 'none' }], { duration: duration * 0.9, easing });
      }
    }
  }

  // Slide something's height open or shut; resolves when done.
  function height(el, open, duration = 220) {
    if (!el) return Promise.resolve();
    if (reduced() || typeof el.animate !== 'function') return Promise.resolve();
    const h = el.scrollHeight;
    // The padding goes with the height: animating the height alone left the
    // padding standing, an empty strip that vanished only once the animation
    // had finished (shutting) or appeared at once on the click (opening).
    // Border-box, so the height being animated includes it.
    const cs = getComputedStyle(el);
    const full = { height: h + 'px', paddingTop: cs.paddingTop, paddingBottom: cs.paddingBottom, opacity: 1, overflow: 'hidden', boxSizing: 'border-box' };
    const none = { height: '0px', paddingTop: '0px', paddingBottom: '0px', opacity: 0, overflow: 'hidden', boxSizing: 'border-box' };
    const frames = open ? [none, full] : [full, none];
    // It holds where it ends. Shutting, without that the element sprang back
    // to its full height for the frames before the caller took it out, and
    // whatever measured the list then (the groups' FLIP) slid everything
    // under it back up from there: the hop at the end of folding a group.
    // Either way it can be turned round part-way (the animation is on the
    // promise, to reverse), so it may end at either size: the caller cancels
    // it once its own state has caught up. `both`, because one turned round
    // ends back at its START, which `forwards` does not hold: it snapped to
    // full height for the frame the list was measured in, and the cards slid
    // back from there.
    const a = el.animate(frames, { duration, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)', fill: 'both' });
    const done = a.finished.catch(() => { });
    done.animation = a;
    return done;
  }

  // Fade something out before it goes; resolves when done.
  function out(el, duration = 180) {
    if (!el || reduced() || typeof el.animate !== 'function') return Promise.resolve();
    return el.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'scale(0.97)' }],
      { duration, easing: 'ease-in', fill: 'forwards' }).finished.catch(() => { });
  }

  window.Flip = { capture, play, height, out };
})();
