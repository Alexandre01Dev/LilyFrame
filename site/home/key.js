// The words that matter in the texts of the page (key.css): each gets its ground once, when one has come down to it.
const eye = new IntersectionObserver(all => { for (const { target: e, isIntersecting: here } of all) if (here) { eye.unobserve(e); e.dataset.waits = 'no' } }, { rootMargin: '0px 0px -7% 0px' })
export const keys = root => { for (const e of root.querySelectorAll('[data-strong]')) { e.dataset.waits = 'yes'; eye.observe(e) } }
