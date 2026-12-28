import sys, tkinter
from lilyframe.tk import Page

root = tkinter.Tk()
root.title("Lily Pad Hotel")
page = Page(root, sys.argv[1], width=320, height=500)
page.pack()
root.mainloop()
