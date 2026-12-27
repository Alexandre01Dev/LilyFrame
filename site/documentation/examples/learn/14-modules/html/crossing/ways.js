// In how many ways a frog crosses some lily pads, when it jumps one
// or two at a time.
function ways(pads) {
  return pads < 2 ? 1 : ways(pads - 1) + ways(pads - 2);
}

onmessage = ({ data }) => postMessage(ways(data));
