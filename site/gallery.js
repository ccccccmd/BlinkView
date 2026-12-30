// Show one photo at a time. The same image supplies both the sky and the ridge.
(() => {
  const hero = document.querySelector('.hero');
  const frames = [...hero.querySelectorAll('.scene')];
  const thumbs = [...hero.querySelectorAll('.thumbs button')];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  let current = 0;
  let target = 0;
  let serial = 0;

  async function show(position) {
    const turn = ++serial;
    const index = target = (position + frames.length) % frames.length;
    if (index === current) return;
    const next = frames[index];
    const images = [...next.querySelectorAll('img')];
    images.forEach(image => { image.loading = 'eager'; });
    await Promise.all(images.map(image => image.decode().catch(() => {})));
    if (serial !== turn) return;
    if (images.some(image => !image.naturalWidth)) {
      target = current;
      return;
    }
    const previous = frames[current];
    const backward = (index + 1) % frames.length === current;
    current = index;
    for (const frame of frames) {
      frame.getAnimations({ subtree: true }).forEach(animation => animation.cancel());
      frame.hidden = frame !== previous && frame !== next;
    }
    thumbs.forEach((thumb, i) => thumb.setAttribute('aria-pressed', String(i === index)));
    hero.querySelector('.counter').textContent = String(index + 1).padStart(2, '0') + ' / 03';
    hero.querySelector('.file').textContent = thumbs[index].dataset.name;
    if (!reduced.matches && next.animate) {
      const offset = Math.min(innerWidth * .045, 60) * (backward ? -1 : 1);
      const enter = images.map(image => image.animate([
        { opacity: 0, transform: 'translateX(' + offset + 'px) scale(1.055)' },
        { opacity: 1, transform: 'none' },
      ], { duration: 520, easing: 'cubic-bezier(.2,.72,.23,1)' }));
      previous.querySelectorAll('img').forEach(image => image.animate(
        [{ opacity: 1 }, { opacity: 0 }], { duration: 380, fill: 'forwards' }));
      await enter[0].finished.catch(() => {});
    }
    if (frames[current] !== previous) previous.hidden = true;
  }

  thumbs.forEach((button, index) => button.addEventListener('click', () => show(index)));
  hero.querySelector('.prev').addEventListener('click', () => show(target - 1));
  hero.querySelector('.next').addEventListener('click', () => show(target + 1));
  document.addEventListener('keydown', event => {
    if (!['ArrowRight', 'ArrowLeft'].includes(event.key) || event.defaultPrevented ||
        event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (!(event.target === document.body || hero.contains(event.target))) return;
    if (hero.getBoundingClientRect().bottom < innerHeight * .45) return;
    event.preventDefault();
    show(target + (event.key === 'ArrowLeft' ? -1 : 1));
    if (thumbs.includes(event.target)) thumbs[target].focus({ preventScroll: true });
  });

  let start;
  hero.addEventListener('pointerdown', event => {
    if (event.target.closest('a,button') || !event.isPrimary || event.button !== 0) return;
    start = [event.clientX, event.clientY];
    hero.setPointerCapture(event.pointerId);
  });
  hero.addEventListener('pointercancel', () => { start = null; });
  hero.addEventListener('pointerup', event => {
    if (!start) return;
    const dx = event.clientX - start[0];
    const dy = event.clientY - start[1];
    start = null;
    if (Math.abs(dx) > Math.max(42, 1.4 * Math.abs(dy))) show(target + (dx < 0 ? 1 : -1));
  });
})();
