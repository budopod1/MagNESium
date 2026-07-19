import sys
from PIL import Image

try:
    path = sys.argv[1]
except IndexError:
    sys.exit("Expected path to iNES file")

try:
    with open(path, "rb") as file:
        data_bytes = file.read()
except IOError:
    sys.exit("Cannot read specified file")

if not data_bytes.startswith(bytes((0x4E, 0x45, 0x53, 0x1A))):
    sys.exit("Expected iNES file")

prg_rom_size = data_bytes[4] * 0x4000
chr_rom_size = data_bytes[5] * 0x2000

if chr_rom_size == 0:
    sys.exit("Specified file has no CHR ROM")

chr_rom_start = 16+prg_rom_size
chr_rom = data_bytes[chr_rom_start:chr_rom_start+chr_rom_size]

img = Image.new("P", (16*8*2, 16*8))
img.putpalette([
    0x00, 0x00, 0x00, 0x00,
    0xFF, 0x00, 0x00, 0xFF,
    0x00, 0xFF, 0x00, 0xFF,
    0x00, 0x00, 0xFF, 0xFF,
] * 64, rawmode="RGBA")

def transfer_tile(base_addr, img_x, img_y):
    for fine_y in range(8):
        addr_1 = base_addr | fine_y
        addr_2 = addr_1 | 0b1000
        byte_1 = chr_rom[addr_1]
        byte_2 = chr_rom[addr_2]
        for fine_x in range(8):
            shift_amount = 7 - fine_x
            bit_1 = (byte_1 >> shift_amount) & 1
            bit_2 = (byte_2 >> shift_amount) & 1
            pattern_color = bit_1 + (bit_2 << 1)
            img.putpixel(
                (img_x + fine_x, img_y + fine_y),
                pattern_color
            )

for nametable in (0, 1):
    for x in range(16):
        for y in range(16):
            transfer_tile(
                nametable << 12 | y << 8 | x << 4,
                (nametable * 16 + x) * 8, y * 8
            )

img.show()
