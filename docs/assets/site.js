(() => {
    const header = document.querySelector('.site-nav');
    const toggle = document.querySelector('.nav-toggle');
    const links = document.getElementById('primary-navigation');

    if (!header || !toggle || !links) return;

    const mobile = window.matchMedia('(max-width: 768px)');
    let open = false;

    const syncVisibility = () => {
        if (!mobile.matches) {
            links.removeAttribute('aria-hidden');
            return;
        }
        links.setAttribute('aria-hidden', String(!open));
    };

    const setOpen = (next, focusToggle = false) => {
        open = next;
        header.classList.toggle('nav-open', open);
        toggle.setAttribute('aria-expanded', String(open));
        toggle.setAttribute('aria-label', open ? 'Close navigation menu' : 'Open navigation menu');
        syncVisibility();
        if (focusToggle) toggle.focus();
    };

    toggle.addEventListener('click', () => setOpen(!open));

    links.addEventListener('click', event => {
        if (event.target.closest('a')) setOpen(false);
    });

    document.addEventListener('click', event => {
        if (open && !header.contains(event.target)) setOpen(false);
    });

    document.addEventListener('keydown', event => {
        if (event.key === 'Escape' && open) setOpen(false, true);
    });

    const handleBreakpoint = () => {
        if (!mobile.matches) open = false;
        header.classList.toggle('nav-open', open && mobile.matches);
        toggle.setAttribute('aria-expanded', String(open && mobile.matches));
        syncVisibility();
    };

    if (mobile.addEventListener) mobile.addEventListener('change', handleBreakpoint);
    else mobile.addListener(handleBreakpoint);

    setOpen(false);
})();
