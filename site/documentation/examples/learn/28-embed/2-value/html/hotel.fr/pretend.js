// Joue le programme, quand il n’y en a pas derrière :
// l’ascenseur va et vient pour quelqu’un d’autre.
const ride = [0, 1, 2, 3, 3, 2, 1, 0];
const pretend = {
  watch(name, tell) {
    let at = 0;
    tell(0);
    setInterval(() => tell(ride[++at % ride.length]), 600);
  },
};
