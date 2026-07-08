import sys

with open(sys.argv[1], "rb") as file:
    for i in range(64):
        r, g, b = map(int, file.read(3))
        color = (r << 16) | (g << 8) | b
        print(f"{i:#04x} => {color:#08x},")
