// The programs a reader can use in the page (<Live>, shell/site.fletx). Each is already drawn in the HTML as it starts. Its
// script comes when it is about to be seen, and puts the same picture in its place, alive.
{
    const start = async (place) => {
        const { root } = await import(new URL(place.dataset.live, document.baseURI));
        place.replaceChildren(root);
    };
    const near = new IntersectionObserver((places) => {
        for (const { target, isIntersecting } of places) {
            if (!isIntersecting) continue;
            near.unobserve(target);
            start(target).catch((problem) => console.error("The program could not be loaded.", problem));
        }
    }, { rootMargin: "400px" });
    for (const place of document.querySelectorAll("[data-live]")) near.observe(place);
}
