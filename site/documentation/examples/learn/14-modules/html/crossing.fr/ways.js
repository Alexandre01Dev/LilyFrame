// Par combien de chemins une grenouille traverse des nénuphars, quand
// elle en saute un ou deux à la fois.
function ways(pads) {
  return pads < 2 ? 1 : ways(pads - 1) + ways(pads - 2);
}

onmessage = ({ data }) => postMessage(ways(data));
