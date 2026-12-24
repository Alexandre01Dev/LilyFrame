// What the site says to machines: the <head> of a page (search engines, previews of a link), sitemap.xml, robots.txt, and
// llms.txt for the agents that write code. Every address starts from the one of tools/settings.json.
import { escapeAttribute } from "./document.mjs";

/** The address of a page. That of a folder's first page is the folder's. */
export const addressOf = (settings, language, id) => `${settings.address}/${language}/${id.replace(/(^|\/)index$/, "$1")}${/(^|\/)index$/.test(id) ? "" : ".html"}`;

// The country that a preview asks for beside the language (og:locale).
const TERRITORY = { en: "en_US", fr: "fr_FR", es: "es_ES", "pt-BR": "pt_BR", de: "de_DE", ru: "ru_RU", "zh-Hans": "zh_CN", ja: "ja_JP", ko: "ko_KR", ar: "ar_AR" };

/**
 * The lines of a page's <head> that depend on where it stands. A page without a translation says that its address is the
 * English page's; the links to the other languages name those where the page has words of its own. files are the ways to
 * the icon, the picture of a preview and the Markdown; hidden is true for a page that no search engine should list.
 */
export function headLinks({ settings, pages, id, title, description, translatedIn, files, hidden }) {
    const { locales, language } = pages;
    const words = pages.wordsOf(id);
    const address = addressOf(settings, words, id);
    const tags = [];
    const link = (rel, href, more = "") => tags.push(`<link rel="${rel}" href="${escapeAttribute(href)}"${more}>`);
    const meta = (kind, name, content) => tags.push(`<meta ${kind}="${name}" content="${escapeAttribute(content)}">`);
    if (hidden) meta("name", "robots", "noindex");
    else {
        link("canonical", address);
        const others = locales.codes.filter(translatedIn);
        if (others.length > 1) {
            for (const code of others) link("alternate", addressOf(settings, code, id), ` hreflang="${code}"`);
            link("alternate", addressOf(settings, locales.source, id), ' hreflang="x-default"');
        }
        if (files.markdown) link("alternate", files.markdown, ' type="text/markdown"');
        meta("property", "og:type", id === "index" ? "website" : "article");
        meta("property", "og:site_name", settings.name);
        meta("property", "og:title", title);
        meta("property", "og:description", description);
        meta("property", "og:url", address);
        meta("property", "og:locale", TERRITORY[words] ?? words.replace("-", "_"));
        if (files.preview) {
            meta("property", "og:image", files.preview);
            meta("property", "og:image:width", "1200");
            meta("property", "og:image:height", "630");
            meta("name", "twitter:card", "summary_large_image");
        }
    }
    if (files.icon) link("icon", files.icon, ' type="image/svg+xml"');
    return tags.join("\n");
}

/** sitemap.xml: every page in every language that has words for it. list is [{ id, languages }]. */
export function sitemap(settings, source, list) {
    const lines = list.flatMap(({ id, languages }) => languages.map((language) => {
        const others = languages.length < 2 ? "" : [...languages.map((code) => [code, code]), ["x-default", source]]
            .map(([name, code]) => `<xhtml:link rel="alternate" hreflang="${name}" href="${addressOf(settings, code, id)}"/>`).join("");
        return `<url><loc>${addressOf(settings, language, id)}</loc>${others}</url>`;
    }));
    return `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n${lines.join("\n")}\n</urlset>\n`;
}

export const robots = (settings) => `User-agent: *\nAllow: /\n\nSitemap: ${settings.address}/sitemap.xml\n`;

/**
 * llms.txt: what an agent reads first. text is Site/llms.txt, where {install} is how Froglet is installed and {pages} the
 * list of the pages, each with the address of its Markdown and its description. describe(id) gives the description.
 */
export function llms(settings, pages, text, describe) {
    const { locales } = pages;
    const { release } = settings;
    const install = release
        ? [`${locales.say(locales.source, "install.since", { date: release.date })} ${locales.text(locales.source, "install.files")}: ${release.address}`, ...release.commands.map(({ system, text }) => `${system}:\n\n\`\`\`sh\n${text}\n\`\`\``)].join("\n\n")
        : locales.text(locales.source, "install.notYet");
    const parts = pages.parts.filter((part) => part.id !== "front").map((part) => {
        const groups = [...part.groups].map(([group, list]) => {
            const lines = list.filter((page) => pages.written(page.id)).map(({ id }) => {
                const description = describe(id);
                return `- [${pages.title(id)}](${settings.address}/${locales.source}/${id}.md)${description ? `: ${description}` : ""}`;
            });
            return lines.length === 0 ? "" : `${group ? `### ${group}\n\n` : ""}${lines.join("\n")}`;
        }).filter(Boolean);
        return groups.length === 0 ? "" : `## ${pages.partTitle(part.id)}\n\n${groups.join("\n\n")}`;
    }).filter(Boolean);
    return text.replace("{install}", () => install).replace("{pages}", () => parts.join("\n\n"));
}
