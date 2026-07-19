import sys
from PIL import Image

path = sys.argv[1]
img = Image.open(path)

bg = Image.new("P", (256, 240), color=0x0F)

color_map = []
with open(sys.argv[2], "rb") as file:
    for i in range(64):
        color_map.extend(map(int, file.read(3)))

bg.putpalette(color_map * 4, rawmode="RGB")

def put_tile(src_x, src_y, dest_x, dest_y, palette):
    for fine_x in range(8):
        for fine_y in range(8):
            src_val = img.getpixel((src_x * 8 + fine_x, src_y * 8 + fine_y))
            if src_val == 0:
                continue
            dest_val = palette[src_val]
            bg.putpixel((dest_x * 8 + fine_x, dest_y * 8 + fine_y), dest_val)

def get_chr_pos(chr):
    chr = chr.lower()
    if "0" <= chr <= "9":
        n = ord(chr) - ord("0")
    elif "a" <= chr <= "z":
        n = ord(chr) - ord("a") + 10
    elif chr == " ":
        n = 36
    elif chr == "+":
        n = 37
    elif chr == ":":
        n = 38
    elif chr == "/":
        n = 39
    else:
        raise ValueError(f"No known src pos for {chr!r}")
    return (16 + (n % 16), n // 16)

def write_line(txt, dest_x, dest_y, palette):
    for i, chr in enumerate(txt):
        put_tile(*get_chr_pos(chr), dest_x+i, dest_y, palette)

def write_message(txt, dest_x, dest_y, palette):
    for j, line in enumerate(txt.split("\n")):
        write_line(line, dest_x, dest_y+j, palette)

msg = """KEYBINDS
CTRL+O:OPEN ROM/SAVESTATE
CTRL+R:RELOAD FILE
CTRL+S:CREATE SAVESTATE
CTRL+SPACE:PAUSE/UNPAUSE
F:FRAME ADVANCE
Z:FAST FORWARD

GAME CONTROLS
UP:    W
LEFT:  A
DOWN:  S
RIGHT: D
A:     SPACE
B:     SHIFT
SELECT:E
START: ENTER OR Q"""
write_message("MAG   IUM", 5, 4, [0x0F, 0x28, 0x28, 0x28])
write_message("NES", 8, 4, [0x0F, 0x38, 0x38, 0x38])
write_message(msg, 2, 7, [0x0F, 0x30, 0x30, 0x30])

bg.show()

with open("welcomescreen.bin", "wb") as file:
    for y in range(240):
        for x in range(256):
            val = bg.getpixel((x, y))
            file.write(bytes([val]))
