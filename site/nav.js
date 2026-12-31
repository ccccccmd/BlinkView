'use strict';

const menu = document.querySelector('#menu');
const nav = document.querySelector('#navigation');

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
