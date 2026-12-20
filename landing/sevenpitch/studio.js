(() => {
  const toggle = document.querySelector('#openNav');
  const nav = document.getElementById('mainNav');
  const bar = toggle.closest('.topbar-inner');
  const show = open => {
    toggle.setAttribute('aria-expanded', String(open));
    nav.classList.toggle('open', open);
    bar.classList.toggle('expanded', open);
    if (open) bar.style.setProperty('--menu-height', nav.offsetHeight + 'px');
  };
  toggle.onclick = () => show(!nav.classList.contains('open'));
  nav.addEventListener('click', () => show(false));
  document.addEventListener('click', e => { if (!bar.contains(e.target)) show(false) });
  document.addEventListener('keydown', e => {
    if (e.key === 'Escape' && nav.classList.contains('open')) { show(false); toggle.focus() }
  });
  window.addEventListener('resize', () => show(false));
  const level = document.querySelector('.level');
  if (level) for(let i=0;i<76;i++){
    const el = document.createElement('i');
    el.style.height = (13+74*Math.abs(Math.sin(i*2.125)*Math.cos(i*.22)))+'%';
    level.append(el);
  }
  // The localized link text stays intact. Decorative symbols are replaced by the shared controls.
  for (const el of document.querySelectorAll('.btn,.hint,.topbar-nav a,.tab-btn')) {
    const first = el.firstChild;
    if(first?.nodeType === Node.TEXT_NODE) first.nodeValue = first.nodeValue.replace(/^\s*[↓←▶📚📖☕⚡🆕🧩]\uFE0F?\s*/u,'').replace(/\s*[↗→]$/u,'');
  }
})();
