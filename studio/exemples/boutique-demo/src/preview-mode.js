// The local Studio preview sends public settings only. Keep the static application unchanged elsewhere.
(() => {
    function apply() {
        const mode = window.lilyMode;
        if (!mode) return;
        const summary = document.getElementById("indicateurs");
        if (summary) summary.style.display = mode.indicators ? "" : "none";
        const rows = document.querySelectorAll('#tableau [id^="commande-"]');
        rows.forEach((row, i) => { row.style.display = i < mode.limit ? "" : "none"; });
        const button = document.getElementById("exporter");
        if (button) button.dataset.quickExport = String(mode.quickExport("demo"));
    }
    window.addEventListener("lily-mode", apply);
    window.addEventListener("DOMContentLoaded", () => {
        if (window.lilyMode) apply();
        if (document.querySelector('script[src="/__lily/sonde.js"]'))
            new MutationObserver(apply).observe(document.body, { childList: true, subtree: true });
    });
})();
