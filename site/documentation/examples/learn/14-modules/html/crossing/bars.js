// One bar for each value, the largest as high as the chart.
export function bars(chart, values) {
  const top = Math.max(1, ...values);
  chart.replaceChildren(...values.map((value) => {
    const bar = document.createElement('i');
    bar.style.height = `${Math.floor(value * 100 / top)}%`;
    return bar;
  }));
}
