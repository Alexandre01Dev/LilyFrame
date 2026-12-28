import sys, tkinter
from lilyframe.tk import Page
from lift import Lift

root = tkinter.Tk()
root.title("Hôtel du Nénuphar")
page = Page(root, sys.argv[1], width=320, height=500)
page.pack()

lift = Lift()
page.view.define("go", lift.go)

def tick():
    lift.step()
    page.view.set("floor", lift.floor)
    root.after(600, tick)

tick()
root.mainloop()
