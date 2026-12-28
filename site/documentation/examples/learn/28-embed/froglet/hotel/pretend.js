// Plays the program, where there is none behind the page:
// the lift of lift.py, in JavaScript.
const lift = { floor: 0, wanted: 0 };
const pretend = {
  watch(name, tell) {
    tell(lift.floor);
    setInterval(() => {
      if (lift.floor === lift.wanted) return;
      lift.floor += Math.sign(lift.wanted - lift.floor);
      tell(lift.floor);
    }, 600);
  },
  app: { go(floor) { lift.wanted = floor; } },
};
