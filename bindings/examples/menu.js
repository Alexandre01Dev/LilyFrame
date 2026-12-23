const { values } = lilyframe;

// What the application gives before the page starts stays; these are for what it does not give.
values.name ??= "";
values.volume ??= 50;

lilyframe.watch("volume", volume => {
    document.getElementById("volume").textContent = volume;
    values.muted = volume === 0;
});

function change(by) {
    values.volume = Math.max(0, Math.min(100, values.volume + by));
    return values.volume;
}

document.getElementById("less").onclick = () => change(-10);
document.getElementById("more").onclick = () => change(10);

// For the application: page.call("change", -50).
lilyframe.provide({ change });
