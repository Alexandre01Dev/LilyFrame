// Joue le programme, quand il n’y en a pas derrière :
// l’ascenseur de lift.py, en JavaScript.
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
