// Une barre par valeur, la plus grande aussi haute que le dessin.
export function bars(chart, values) {
  const top = Math.max(1, ...values);
  chart.replaceChildren(...values.map((value) => {
    const bar = document.createElement('i');
    bar.style.height = `${Math.floor(value * 100 / top)}%`;
    return bar;
  }));
}
