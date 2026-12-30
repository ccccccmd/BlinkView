'use strict';

const $ = selector => document.querySelector(selector);
const all = selector => Array.from(document.querySelectorAll(selector));
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
const menu = $('#menu');
const nav = $('#navigation');

function setMenu(open) {
  menu.setAttribute('aria-expanded', String(open));
  nav.classList.toggle('open', open);
}
menu.addEventListener('click', event => {
  const open = !nav.classList.contains('open');
  setMenu(open);
  if (open && !event.detail) nav.querySelector('a').focus();
});
matchMedia('(min-width: 861px)').addEventListener('change', () => setMenu(false));
document.addEventListener('click', event => {
  if (!menu.contains(event.target)) setMenu(false);
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && nav.classList.contains('open')) {
    setMenu(false);
    menu.focus();
  }
});

const tabs = all('[role=tab]');
const panels = all('[role=tabpanel]');
const horizontal = matchMedia('(min-width: 761px) and (max-width: 960px)');
function orient() {
  $('.chapters').setAttribute('aria-orientation', horizontal.matches ? 'horizontal' : 'vertical');
}
orient();
horizontal.addEventListener('change', orient);

const stage = $('.stage');
const images = panels.map(panel => panel.querySelector('img'));
const ease = 'cubic-bezier(.22,.68,.22,1)';
let selected = 0;
let request = 0;

function warm(index) {
  const image = images[index];
  image.loading = 'eager';
  return image.decode().catch(() => {});
}

function transition(from, to) {
  stage.querySelectorAll('.outgoing').forEach(layer => layer.remove());
  if (reduced.matches || !stage.animate) return;
  const layer = document.createElement('div');
  layer.className = 'outgoing';
  layer.setAttribute('aria-hidden', 'true');
  const image = images[from].cloneNode();
  layer.append(image);
  stage.append(layer);
  if (from > 1 && to > 1) {
    // Keep the frame and toolbar stationary as the previous page moves away.
    layer.style.clipPath = 'inset(6.61% 20% 0 0)';
    image.animate([{ transform: 'none' }, { transform: 'translateY(' + (from < to ? -22 : 22) + 'px)' }],
      { duration: 225, easing: ease });
  }
  const fade = layer.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 210, easing: ease });
  fade.onfinish = () => layer.remove();
}

async function select(index) {
  const ticket = ++request;
  stage.setAttribute('aria-busy', 'true');
  await warm(index);
  if (ticket !== request) return;
  stage.removeAttribute('aria-busy');
  if (index === selected) return;
  transition(selected, index);
  selected = index;
  tabs.forEach((tab, i) => {
    tab.setAttribute('aria-selected', String(i === index));
    tab.tabIndex = i === index ? 0 : -1;
    panels[i].hidden = i !== index;
  });
}

tabs.forEach((tab, i) => {
  tab.addEventListener('pointerenter', () => warm(i), { once: true });
  tab.addEventListener('focus', () => warm(i), { once: true });
  tab.addEventListener('click', () => select(i));
  tab.addEventListener('keydown', event => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    const next = (i + 1) % tabs.length;
    const prev = (i + tabs.length - 1) % tabs.length;
    const index = new Map([
      ['ArrowDown', next], ['ArrowRight', next], ['ArrowUp', prev], ['ArrowLeft', prev],
      ['Home', 0], ['End', tabs.length - 1], ['1', 0], ['g', 1], ['w', 2], ['PageDown', 3],
    ]).get(event.key);
    if (index === undefined) return;
    event.preventDefault();
    select(index);
    tabs[index].focus({ preventScroll: true });
  });
});

const metrics = all('[data-metric]');
const rows = all('[data-values]');
const units = $('#unit').dataset.metrics.split('|');
const meaning = $('.meaning');
const explanations = meaning.dataset.explanations.split('|');
const samples = rows.map(row => row.dataset.values.split(',').map(Number));
const timeMax = Math.max(...samples.flatMap(values => values.slice(0, 2)));
const memoryMax = Math.max(...samples.map(values => values[2]));
metrics.forEach((button, index) => {
  button.addEventListener('click', () => {
    const ceiling = index === 2 ? memoryMax : timeMax;
    metrics.forEach(control => control.setAttribute('aria-pressed', String(control === button)));
    $('#unit').textContent = units[index];
    meaning.textContent = explanations[index];
    rows.forEach((row, i) => {
      const value = samples[i][index];
      row.querySelector('.value').textContent = value.toFixed(2);
      row.querySelector('rect').setAttribute('width', (value * 100 / ceiling) + '%');
    });
  });
});

const preview = $('#preview');
const magnify = $('.magnify');
const photo = magnify.querySelector('img');
let zoomed = false;
function zoom(active) {
  zoomed = active;
  magnify.setAttribute('aria-pressed', String(active));
}
function position(event) {
  const box = magnify.getBoundingClientRect();
  const clamp = x => Math.max(0, Math.min(x, 1)) * 100 + '%';
  photo.style.setProperty('--x', event.detail === 0 && event.type === 'click' ? '50%' : clamp((event.clientX - box.left) / box.width));
  photo.style.setProperty('--y', event.detail === 0 && event.type === 'click' ? '50%' : clamp((event.clientY - box.top) / box.height));
}
let opener;
let closing = false;
let dragged = false;
let down;

function travel(reverse) {
  if (reduced.matches || !magnify.animate || !opener) return;
  const start = opener.getBoundingClientRect();
  const end = magnify.getBoundingClientRect();
  if (!start.width || !end.width || start.bottom < 0 || start.top > innerHeight) return;
  const x = start.left + start.width / 2 - end.left - end.width / 2;
  const y = start.top + start.height / 2 - end.top - end.height / 2;
  const origin = 'translate(-50%,-50%) translate(' + x + 'px,' + y + 'px) scale(' + start.width / end.width + ')';
  return magnify.animate([{ transform: origin }, { transform: 'translate(-50%,-50%)' }], {
    duration: reverse ? 190 : 240, easing: ease, direction: reverse ? 'reverse' : 'normal',
  });
}

all('.enlarge').forEach(link => link.addEventListener('click', event => {
  if (!preview.showModal || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  opener = link;
  photo.loading = 'eager';
  photo.src = link.href;
  photo.alt = link.querySelector('img').alt;
  zoom(false);
  preview.showModal();
  photo.decode().then(() => {
    if (preview.open && !closing && !zoomed) travel(false);
  }).catch(() => {});
}));

async function closePreview() {
  if (closing) return;
  closing = true;
  preview.classList.add('leaving');
  zoom(false);
  magnify.getAnimations().forEach(animation => animation.cancel());
  const animation = travel(true);
  if (animation) await animation.finished.catch(() => {});
  preview.close();
  preview.classList.remove('leaving');
  opener?.focus({ preventScroll: true });
  closing = false;
}
preview.addEventListener('cancel', event => {
  event.preventDefault();
  closePreview();
});
preview.addEventListener('click', event => {
  if (event.target === preview || event.target.closest('.close')) closePreview();
});
magnify.addEventListener('click', event => {
  if (closing || (event.detail && dragged)) return;
  if (!zoomed) position(event);
  zoom(!zoomed);
});
magnify.addEventListener('pointerdown', event => {
  dragged = false;
  down = { x: event.clientX, y: event.clientY };
  if (zoomed) magnify.setPointerCapture(event.pointerId);
});
magnify.addEventListener('pointermove', event => {
  if (!zoomed || closing) return;
  if (down && Math.hypot(event.clientX - down.x, event.clientY - down.y) > 5) dragged = true;
  if (event.pointerType === 'mouse' || down) position(event);
});
magnify.addEventListener('pointerup', () => { down = null; });
magnify.addEventListener('pointercancel', () => { down = null; });
magnify.addEventListener('keydown', event => {
  if (!zoomed || !['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(event.key)) return;
  event.preventDefault();
  const axis = ['ArrowUp', 'ArrowDown'].includes(event.key) ? '--y' : '--x';
  const pos = parseFloat(photo.style.getPropertyValue(axis) || '50');
  const add = ['ArrowUp', 'ArrowLeft'].includes(event.key) ? -10 : 10;
  photo.style.setProperty(axis, Math.max(0, Math.min(100, pos + add)) + '%');
});
