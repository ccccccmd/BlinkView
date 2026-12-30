// Show one photo at a time. The same image supplies both the sky and the ridge.
(() => {
  const hero = document.querySelector('.hero');
  const ridges = hero.querySelectorAll('.crest');
  const frames = [...hero.querySelectorAll('.scene')].map((sky, index) => [sky, ridges[index]]);
  const strip = hero.querySelector('.thumbs');
  const thumbs = [...strip.querySelectorAll('button')];
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const delay = 3000;
  let playing = !reduced.matches;
  let pausedByUser = false;
  let inView = false;
  let timer;
  let warmup;
  let start;
  let current = 0;
  let target = 0;
  let serial = 0;

  function cancel() {
    clearTimeout(warmup);
    clearTimeout(timer);
    timer = null;
  }

  function schedule() {
    cancel();
    if (!playing || !inView || document.hidden || start) return;
    // Warm only the next panorama, after the first paint. Both layers share its URL.
    const next = (current + 1) % frames.length;
    warmup = setTimeout(() => { frames[next][0].loading = 'eager'; }, delay / 2);
    timer = setTimeout(() => show(next, timer), delay);
  }

  function updateThumbs() {
    thumbs.forEach((thumb, index) => {
      thumb.setAttribute('aria-pressed', String(index === current));
      if (index === current) {
        thumb.setAttribute('aria-description', playing ? strip.dataset.pause : strip.dataset.play);
      } else {
        thumb.removeAttribute('aria-description');
      }
    });
  }

  function setPlaying(enabled) {
    playing = enabled;
    updateThumbs();
    schedule();
  }

  async function show(position, tick = null) {
    const turn = ++serial;
    const index = (position + frames.length) % frames.length;
    if (tick === null) {
      cancel();
      target = index;
    }
    if (index === current) return schedule();
    const next = frames[index];
    const images = [next[0], next[1].querySelector('img')];
    images.forEach(image => { image.loading = 'eager'; });
    await Promise.all(images.map(image => image.decode().catch(() => {})));
    // Ignore stale decodes, including a timer cancelled while its image was loading.
    if (serial !== turn || (tick !== null && tick !== timer)) return;
    if (images.some(image => !image.naturalWidth)) {
      target = current;
      return schedule();
    }
    const previous = frames[current];
    const forward = index > current;
    target = current = index;
    schedule();
    for (const frame of frames) {
      for (const layer of frame) {
        layer.getAnimations({ subtree: true }).forEach(animation => animation.cancel());
        layer.hidden = frame !== previous && frame !== next;
      }
    }
    updateThumbs();
    if (!reduced.matches && next[0].animate) {
      // Fade only the upper sky so the background never flashes through.
      const fade = (layer, opacity) => layer.animate({ opacity }, {
        duration: 520, easing: 'ease-in-out', fill: 'forwards',
      });
      const sky = forward ? fade(next[0], [0, 1]) : fade(previous[0], [1, 0]);
      const animations = [sky, fade(previous[1], [1, 0]), fade(next[1], [0, 1])];
      await sky.finished.catch(() => {});
      animations.forEach(animation => animation.cancel());
    }
    if (frames[current] !== previous) previous.forEach(layer => { layer.hidden = true; });
  }

  thumbs.forEach((button, index) => button.addEventListener('click', () => {
    if (index !== current || target !== current) return show(index);
    pausedByUser = playing;
    setPlaying(!playing);
  }));
  reduced.addEventListener('change', () => setPlaying(!reduced.matches && !pausedByUser));
  document.addEventListener('visibilitychange', schedule);
  new IntersectionObserver(([entry]) => {
    inView = entry.intersectionRatio >= .35;
    schedule();
  }, { threshold: .35 }).observe(hero);
  setPlaying(playing);

  document.addEventListener('keydown', event => {
    if (!['ArrowRight', 'ArrowLeft'].includes(event.key) || event.defaultPrevented ||
        event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (!(event.target === document.body || hero.contains(event.target))) return;
    if (hero.getBoundingClientRect().bottom < innerHeight * .45) return;
    event.preventDefault();
    show(target + (event.key === 'ArrowLeft' ? -1 : 1));
    if (thumbs.includes(event.target)) thumbs[target].focus({ preventScroll: true });
  });

  hero.addEventListener('pointerdown', event => {
    if (event.target.closest('a,button') || !event.isPrimary || event.button !== 0) return;
    start = [event.clientX, event.clientY];
    schedule();
    hero.setPointerCapture(event.pointerId);
  });
  hero.addEventListener('lostpointercapture', () => {
    if (start) {
      start = null;
      schedule();
    }
  });
  hero.addEventListener('pointerup', event => {
    if (!start) return;
    const dx = event.clientX - start[0];
    const dy = event.clientY - start[1];
    start = null;
    if (Math.abs(dx) > Math.max(42, 1.4 * Math.abs(dy))) show(target + (dx < 0 ? 1 : -1));
    else schedule();
  });
})();
