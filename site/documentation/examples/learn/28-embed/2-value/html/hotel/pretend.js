// Plays the program, where there is none behind the page:
// the lift goes up and down for somebody else.
const ride = [0, 1, 2, 3, 3, 2, 1, 0];
const pretend = {
  watch(name, tell) {
    let at = 0;
    tell(0);
    setInterval(() => tell(ride[++at % ride.length]), 600);
  },
};
