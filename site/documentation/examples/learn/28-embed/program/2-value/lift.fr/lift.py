# L’ascenseur. Il ne sait rien des écrans.
class Lift:
    floor = 0
    wanted = 0

    def go(self, floor):
        self.wanted = floor

    def step(self):
        if self.floor < self.wanted:
            self.floor += 1
        elif self.floor > self.wanted:
            self.floor -= 1
