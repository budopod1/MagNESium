use std::{cell::RefCell, fmt::{self, write}, fs, io, mem, ops::Add, path::Path, rc::Rc, time::Duration};
use serde::{Deserialize, Serialize};

enum NametableMirroring {
    Horizontal,
    Vertical
}

pub struct CartridgeInfo {
    prg_rom: Vec<u8>,
    chr_rom: Vec<u8>,
    nametable_mirroring: NametableMirroring
}

#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
enum VRAMIncr {
    Across = 1,
    Down = 32,
}

#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
enum PatternTable {
    First,
    Second
}

#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
enum SpriteHeight {
    Height8 = 8,
    Height16 = 16,
}

struct Tile {
    id: u8,
    palette: u8,
}

#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
struct Sprite {
    y: u8,
    tile_idx: u8,
    pattern_table: Option<PatternTable>,
    palette: u8,
    behind_bg: bool,
    flip_x: bool,
    flip_y: bool,
    x: u8,
}

#[derive(Deserialize, Serialize)]
struct EvaluatedSprites {
    sprites: Vec<Sprite>,
    sprite_0_present: bool
}

#[derive(Deserialize, Serialize)]
struct PPU {
    io_latch: u8,

    vram_incr: VRAMIncr,
    sprite_pattern_table: PatternTable,
    bg_pattern_table: PatternTable,
    sprite_height: SpriteHeight,
    enable_vblank_nmi: bool,

    left_8_background: bool,
    left_8_sprites: bool,
    render_background: bool,
    render_sprites: bool,
    emphasize_red: bool,
    emphasize_green: bool,
    emphasize_blue: bool,

    v: u16,
    t: u16,
    x: u8,
    w: bool,

    sprite_overflow_flag: bool,
    sprite_0_hit_flag: bool,
    vblank_flag: bool,

    #[serde(with = "serde_arrays")]
    oam: [u8; 256],
    oam_addr: u8,
    oam_dma_request: Option<u8>,
    next_sprites: EvaluatedSprites,

    #[serde(with = "serde_rc")]
    palette: Rc<RefCell<PaletteRAM>>,

    memory: PPUMemMap,
    read_buffer: u8,
}

#[derive(Copy, Clone, Deserialize, Serialize)]
struct Flags {
    c: bool,
    z: bool,
    i: bool,
    d: bool,
    v: bool,
    n: bool,
}

#[derive(Copy, Clone, Deserialize, Serialize)]
struct Registers {
    a: u8,
    x: u8,
    y: u8,
    p: Flags,
    s: u8,
    pc: u16,
}

#[derive(Deserialize, Serialize)]
struct RAMMemDev {
    bytes: Vec<u8>,
    mask: u16
}

#[derive(Deserialize, Serialize)]
struct ROMMemDev {
    bytes: Vec<u8>,
    mask: u16
}

#[derive(Deserialize, Serialize)]
struct IORegistersMemDev {
    #[serde(with = "serde_rc")]
    ppu: Rc<RefCell<PPU>>,
    #[serde(with = "serde_rc")]
    controllers: Rc<RefCell<Controllers>>,
}

#[derive(Deserialize, Serialize)]
struct PaletteRAM {
    data: [u8; 0x20],
    grayscale: bool,
}

#[derive(Deserialize, Serialize)]
enum MemDev {
    RAM {dev: RAMMemDev},
    OpenBus,
    ROM {dev: ROMMemDev},
    PPURegisters {#[serde(with = "serde_rc")] ppu: Rc<RefCell<PPU>>},
    IORegisters {dev: IORegistersMemDev},
    PaletteRAM {#[serde(with = "serde_rc")] palette: Rc<RefCell<PaletteRAM>>},
    Log
}

#[derive(Deserialize, Serialize)]
struct MemMap<const N: usize> {
    devs: Vec<MemDev>,
    #[serde(with = "serde_arrays")]
    mapping: [u8; N],
    last_read: u8
}

type CPUMemMap = MemMap<0x10000>;

type PPUMemMap = MemMap<0x4000>;

enum InterruptType {
    NMI,
    IRQ,
    BRK,
}

#[derive(Copy, Clone)]
struct Instruction {
    opcode: Opcode,
    operand: Operand,
    // the minimum number of cycles for this opcode/addressing combination
    cycles: u64,
}

#[cfg(feature = "instr_log")]
struct InstrLogItem {
    instruction: Instruction,
    addr: u16,
}

#[derive(Deserialize, Serialize)]
struct CPU {
    registers: Registers,
    memory: CPUMemMap,
    cycles: u64,
    last_nmi: bool,
    #[cfg(feature = "instr_log")]
    instr_log: Vec<InstrLogItem>,
}

#[derive(Copy, Clone, Debug, Deserialize, Serialize)]
pub struct ControllerInput {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub a: bool,
    pub b: bool,
    pub select: bool,
    pub start: bool,
}

pub struct FrameInput {
    pub controller_1: ControllerInput,
    pub controller_2: ControllerInput,
}

pub const FRAME_WIDTH: usize = 256;
pub const FRAME_HEIGHT: usize = 240;

pub struct FrameOutput {
    pub picture: [u8; FRAME_WIDTH * FRAME_HEIGHT]
}

#[derive(Deserialize, Serialize)]
struct Controllers {
    input_1: ControllerInput,
    input_2: ControllerInput,
    strobing: bool,
    out_buffer_1: u8,
    out_buffer_2: u8,
}

#[derive(Deserialize, Serialize)]
pub struct State {
    cpu: CPU,
    #[serde(with = "serde_rc")]
    ppu: Rc<RefCell<PPU>>,
    #[serde(with = "serde_rc")]
    controllers: Rc<RefCell<Controllers>>,
    scanline: usize,
    master_cycles: u64,
    frame_count: u64,
}

#[derive(Copy, Clone, Debug)]
enum Addressing {
    Implied,
    Accumulator,
    Immediate,
    Absolute,
    AbsoluteX,
    AbsoluteY,
    ZeroPage,
    ZeroPageX,
    ZeroPageY,
    Relative,
    IndexedIndirectX,
    IndirectIndexedY,
    JMPIndirect,
}

#[derive(Copy, Clone, Debug)]
enum Operand {
    None,
    Accumulator,
    Immediate {value: u8},
    Absolute {addr: u16},
    AbsoluteX {base: u16},
    AbsoluteY {base: u16},
    ZeroPage {addr: u8},
    ZeroPageX {base: u8},
    ZeroPageY {base: u8},
    Relative {offset: i8},
    IndexedIndirectX {base: u8},
    IndirectIndexedY {src: u8},
    JMPIndirect {ptr: u16},
}

#[derive(Copy, Clone, Debug)]
enum ResolvedOperand {
    None,
    Accumulator,
    Immediate {value: u8},
    Pointer {addr: u16, page_cross: bool},
    Relative {offset: i8},
    JMPIndirect {ptr: u16},
}

#[derive(Copy, Clone, Debug)]
enum Opcode {
    BRK,
    ORA,
    ASL,
    PHP,
    BPL,
    CLC,
    JSR,
    AND,
    BIT,
    ROL,
    PLP,
    BMI,
    SEC,
    RTI,
    EOR,
    LSR,
    PHA,
    JMP,
    BVC,
    CLI,
    RTS,
    ADC,
    ROR,
    PLA,
    BVS,
    SEI,
    STA,
    STY,
    STX,
    DEY,
    TXA,
    BCC,
    TYA,
    TXS,
    LDY,
    LDA,
    LDX,
    TAY,
    TAX,
    BCS,
    CLV,
    TSX,
    CPY,
    CMP,
    DEC,
    INY,
    DEX,
    BNE,
    CLD,
    CPX,
    SBC,
    INC,
    INX,
    NOP,
    BEQ,
    SED,
}

struct Opinfo {
    opcode: Opcode,
    addressing: Addressing,
    cycles: u64,
}

impl CartridgeInfo {
    pub fn load(path: &Path) -> io::Result<CartridgeInfo> {
        let contents = fs::read(path)?;
        if !contents.starts_with(&[0x4E, 0x45, 0x53, 0x1A]) {
            return Err(io::Error::other("Specified file is not iNES file"));
        }
        if contents.len() < 16 {
            return Err(io::Error::other("iNES file has no header"));
        }
        let prg_rom_size = (contents[4] as usize) * 0x4000;
        let chr_rom_size = (contents[5] as usize) * 0x2000;
        let flags6 = contents[6];
        let flags7 = contents[7];
        
        let mapper = (flags6 >> 4) | (flags7 & 0xF0);
        if mapper != 0 {
            let msg = format!("Mapper {} is not supported", mapper);
            return Err(io::Error::other(msg));
        }

        let nametable_mirroring = if (flags6 & 1) == 0
            {NametableMirroring::Horizontal} else {NametableMirroring::Vertical};


        if (flags6 & 0b1110) != 0 {
            return Err(io::Error::other("Unsuppported options requested in flags 6"));
        }

        if (flags7 & 0b11) != 0 {
            return Err(io::Error::other("Unsuppported options requested in flags 7"));
        }

        let expected_len = 16 + prg_rom_size + chr_rom_size;
        if contents.len() < expected_len {
            return Err(io::Error::other("File too short"));
        }

        let mut i = 16;

        let prg_rom = contents[i..i+prg_rom_size].to_vec();
        i += prg_rom_size;

        let chr_rom = contents[i..i+chr_rom_size].to_vec();

        Ok(CartridgeInfo { prg_rom, chr_rom, nametable_mirroring })
    }
}

impl PatternTable {
    fn new(bit: bool) -> PatternTable {
        if bit {PatternTable::Second} else {PatternTable::First}
    }

    fn addr(self) -> u16 {
        match self {
            PatternTable::First => 0,
            PatternTable::Second => 0x1000,
        }
    }
}


impl EvaluatedSprites {
    fn empty() -> EvaluatedSprites {
        EvaluatedSprites {sprites: vec![], sprite_0_present: false}
    }
}

impl PPU {
    fn incr_ppu_addr(self: &mut PPU) {
        let incr = self.vram_incr as u16;
        self.v = self.v.wrapping_add(incr);
    }

    fn handle_register_read(self: &mut PPU, addr: u16) -> u8 {
        self.io_latch = match addr % 8 {
            0x2 => {
                self.w = false;
                let result = (self.io_latch & 0b11111)
                    | if self.sprite_overflow_flag {0x20} else {0}
                    | if self.sprite_0_hit_flag {0x40} else {0}
                    | if self.vblank_flag {0x80} else {0};
                self.vblank_flag = false;
                result
            },
            0x4 => self.oam[self.oam_addr as usize],
            0x7 => {
                if (self.v & 0x3000) == 0x3000 {
                    self.read_buffer = self.memory.load_u8(self.v & 0x2FFF);
                    let result = self.memory.load_u8(self.v);
                    self.incr_ppu_addr();
                    result | (self.io_latch & 0b11000000)
                } else {
                    let result = self.read_buffer;
                    self.read_buffer = self.memory.load_u8(self.v);
                    self.incr_ppu_addr();
                    result
                }
            },
            _ => self.io_latch,
        };
        self.io_latch
    }

    fn handle_register_write(self: &mut PPU, addr: u16, val: u8) {
        self.io_latch = val;
        match addr % 8 {
            0x0 => {
                self.t = (self.t & 0b111001111111111)
                    | (((val & 0b11) as u16) << 10);
                self.vram_incr = if (val & 0x4) != 0 {
                    VRAMIncr::Down
                } else {
                    VRAMIncr::Across
                };
                self.sprite_pattern_table = PatternTable::new((val & 0x8) != 0);
                self.bg_pattern_table = PatternTable::new((val & 0x10) != 0);
                self.sprite_height = if (val & 0x20) != 0 {
                    SpriteHeight::Height16
                } else {
                    SpriteHeight::Height8
                };
                // ignore bit 6
                self.enable_vblank_nmi = (val & 0x80) != 0;
            },
            0x1 => {
                self.palette.borrow_mut().grayscale = (val & 0x1) != 0;
                self.left_8_background = (val & 0x2) != 0;
                self.left_8_sprites = (val & 0x4) != 0;
                self.render_background = (val & 0x8) != 0;
                self.render_sprites = (val & 0x10) != 0;
                self.emphasize_red = (val & 0x20) != 0;
                self.emphasize_green = (val & 0x40) != 0;
                self.emphasize_blue = (val & 0x80) != 0;
            },
            // 0x2002 is read only
            0x3 => self.oam_addr = val,
            0x4 => {
                self.oam[self.oam_addr as usize] = if (self.oam_addr & 0b11) == 2
                    {val & 0xE3} else {val};
                self.oam_addr = self.oam_addr.wrapping_add(1);
            },
            0x5 => {
                if !self.w {
                    // 1st write
                    self.t = (val >> 3) as u16 | (self.t & 0b111111111100000);
                    self.x = val & 0b111;
                } else {
                    // 2nd write
                    self.t = (self.t & 0b000110000011111)
                        | (((val >> 3) as u16) << 5)
                        | (((val & 0b111) as u16) << 12);
                }
                self.w = !self.w;
            },
            0x6 => {
                if !self.w {
                    // 1st write
                    self.t = (self.t & 0b000000011111111)
                        | (((val & 0b111111) as u16) << 8);
                } else {
                    // 2nd write
                    self.t = (self.t & 0b111111100000000) | (val as u16);
                    self.v = self.t;
                }
                self.w = !self.w;
            },
            0x7 => {
                self.memory.store_u8(self.v, val);
                self.incr_ppu_addr();
            },
            _ => (),
        };
    }

    fn get_palette_color(&mut self, palette_no: u8, entry_no: u8, is_sprite: bool) -> u8 {
        let addr = (palette_no << 2) | entry_no
            | if is_sprite {0x10} else {0};
        self.palette.borrow().read(addr)
    }

    fn get_tile(
        &mut self, coarse_x: u16, coarse_y: u16, nametable_addr: u16
    ) -> Tile {
        let id_addr = 0x2000
            | nametable_addr
            | (coarse_y << 5 | coarse_x);
        let id = self.memory.load_u8(id_addr);
        let attr_addr = 0x23C0
            | nametable_addr
            | ((coarse_y >> 2) << 3)
            | (coarse_x >> 2);
        let attr_byte = self.memory.load_u8(attr_addr);
        let attr_shift = ((coarse_y & 0b10) << 1) + (coarse_x & 0b10);
        let palette = (attr_byte >> attr_shift) & 0b11;
        Tile {id, palette}
    }

    fn get_pattern_pixel(
        &mut self, id: u8, fine_x: u8, fine_y: u16, flip_x: bool,
        pattern_table: PatternTable
    ) -> u8 {
        let addr_1 = fine_y
            | ((id as u16) << 4)
            | pattern_table.addr();
        let addr_2 = addr_1 | 0b1000;
        let shift_amount = if flip_x {fine_x} else {7 - fine_x};
        let bit_1 = (self.memory.load_u8(addr_1) >> shift_amount) & 1;
        let bit_2 = (self.memory.load_u8(addr_2) >> shift_amount) & 1;
        bit_1 + (bit_2 << 1)
    }

    fn get_sprite(&self, i: u8) -> Sprite {
        let oam_base = (i as usize) << 2;
        let attrs = self.oam[oam_base | 2];
        let mut tile_idx = self.oam[oam_base | 1];
        let mut pattern_table = None;
        if let SpriteHeight::Height16 = self.sprite_height {
            pattern_table = Some(PatternTable::new((tile_idx & 1) != 0));
            tile_idx &= !1;
        }
        Sprite {
            y: self.oam[oam_base],
            tile_idx,
            pattern_table,
            palette: attrs & 3,
            behind_bg: (attrs & 0x20) != 0,
            flip_x: (attrs & 0x40) != 0,
            flip_y: (attrs & 0x80) != 0,
            x: self.oam[oam_base | 3],
        }
    }

    fn get_sprite_pixel(&mut self, sprite: Sprite, x: usize, y: usize) -> Option<u8> {
        let x_off = (x as i64) - (sprite.x as i64);
        if x_off < 0 || x_off >= 8 {
            return None;
        }
        let fine_x = x_off as u8;
        let y_off = y as i64 - (sprite.y as i64 + 1);
        if y_off < 0 || y_off >= self.sprite_height as i64 {
            return None;
        }
        let mut fine_y = y_off as u16;
        if sprite.flip_y {
            fine_y = (self.sprite_height as u16 - 1) - fine_y;
        }
        let pattern_table = sprite.pattern_table
            .unwrap_or(self.sprite_pattern_table);
        Some(self.get_pattern_pixel(
            sprite.tile_idx, fine_x, fine_y,
            sprite.flip_x, pattern_table
        ))
    }

    fn evaluate_sprites(&mut self, y: usize) -> EvaluatedSprites {
        let mut sprites: Vec<Sprite> = Vec::with_capacity(8);
        let mut sprite_0_present = false;

        for n in 0..64 {
            let sprite = self.get_sprite(n);
            let bottom_y = sprite.y.saturating_add(self.sprite_height as u8);
            if !(sprite.y..bottom_y).contains(&(y as u8)) {
                continue;
            }
            if sprites.len() == 8 {
                self.sprite_overflow_flag = true;
                break;
            }
            sprites.push(sprite);
            if n == 0 {
                sprite_0_present = true;
            }
        }

        self.oam_addr = 0;

        EvaluatedSprites {sprites, sprite_0_present}
    }

    fn prerender(&mut self) {
        if self.render_background || self.render_sprites {
            self.v = self.t;
        }
    }
}

impl fmt::Display for Flags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f, "{}{}{}{}{}{}",
            if self.c {"C"} else {"c"},
            if self.z {"Z"} else {"z"},
            if self.i {"I"} else {"i"},
            if self.d {"D"} else {"d"},
            if self.v {"V"} else {"v"},
            if self.n {"N"} else {"n"},
        )
    }
}

impl Flags {
    fn to_byte(self: Flags, b: bool) -> u8 {
        (if self.c {0x1} else {0}
            | if self.z {0x2} else {0}
            | if self.i {0x4} else {0}
            | if self.d {0x8} else {0}
            | if b {0x10} else {0}
            | 0x20
            | if self.v {0x40} else {0}
            | if self.n {0x80} else {0})
    }

    fn from_byte(byte: u8) -> Flags {
        Flags {
            c: (byte & 0x1) != 0,
            z: (byte & 0x2) != 0,
            i: (byte & 0x4) != 0,
            d: (byte & 0x8) != 0,
            v: (byte & 0x40) != 0,
            n: (byte & 0x80) != 0,
        }
    }
    
    fn update_zn(self: &mut Flags, val: u8) {
        self.z = val == 0;
        self.n = (val & 0x80) != 0;
    }
}

impl fmt::Display for Registers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "A: 0x{:0>2X}", self.a)?;
        writeln!(f, "X: 0x{:0>2X}", self.x)?;
        writeln!(f, "Y: 0x{:0>2X}", self.y)?;
        writeln!(f, "P: {}", self.p)?;
        writeln!(f, "S: 0x{:0>2X}", self.s)?;
        writeln!(f, "PC: 0x{:0>4X}", self.pc)?;
        Ok(())
    }
}

impl RAMMemDev {
    fn new(size: usize) -> RAMMemDev {
        if size & (size - 1) != 0 {
            panic!("RAM size must be power of two");
        }
        RAMMemDev { bytes: vec![0u8; size], mask: (size - 1) as u16 }
    }
}

impl ROMMemDev {
    fn new(bytes: Vec<u8>) -> ROMMemDev {
        let len = bytes.len();
        if len & (len - 1) != 0 {
            panic!("ROM size must be power of two");
        }
        ROMMemDev { bytes, mask: (len - 1) as u16 }
    }
}

fn apu_stub_marker() {}

impl IORegistersMemDev {
    fn read(self: &IORegistersMemDev, addr: u16, open_bus: u8) -> u8 {
        match addr {
            0x4015 => {
                apu_stub_marker();
                open_bus & 0b100000
            },
            0x4016 => {
                let mut controllers = self.controllers.borrow_mut();
                // if the controllers are strobing, then the output buffer will
                // be continuously reloaded
                if controllers.strobing {
                    controllers.out_buffer_1 = controllers.input_1.to_byte();
                }
                let bit = controllers.out_buffer_1 & 1;
                // if the controllers are not strobing, out_buffer acts as a shift
                // register. if they are, the value will not change
                if !controllers.strobing {
                    controllers.out_buffer_1 = (controllers.out_buffer_1 >> 1) | 0x80;
                }
                bit | (open_bus & 0b11100000)
            },
            0x4017 => {
                let mut controllers = self.controllers.borrow_mut();
                if controllers.strobing {
                    controllers.out_buffer_2 = controllers.input_2.to_byte();
                }
                let bit = controllers.out_buffer_2 & 1;
                if !controllers.strobing {
                    controllers.out_buffer_2 = (controllers.out_buffer_2 >> 1) | 0x80;
                }
                bit | (open_bus & 0b11100000)
            },
            _ => open_bus,
        }
    }

    fn write(self: &IORegistersMemDev, addr: u16, val: u8) {
        match addr {
            0x4000 => apu_stub_marker(),
            0x4001 => apu_stub_marker(),
            0x4002 => apu_stub_marker(),
            0x4003 => apu_stub_marker(),
            0x4004 => apu_stub_marker(),
            0x4005 => apu_stub_marker(),
            0x4006 => apu_stub_marker(),
            0x4007 => apu_stub_marker(),
            0x4008 => apu_stub_marker(),
            0x4009 => apu_stub_marker(),
            0x400B => apu_stub_marker(),
            0x400C => apu_stub_marker(),
            0x400D => apu_stub_marker(),
            0x400E => apu_stub_marker(),
            0x400F => apu_stub_marker(),
            0x4010 => apu_stub_marker(),
            0x4011 => apu_stub_marker(),
            0x4012 => apu_stub_marker(),
            0x4013 => apu_stub_marker(),
            0x4014 => self.ppu.borrow_mut().oam_dma_request = Option::Some(val),
            0x4015 => apu_stub_marker(),
            0x4016 => {
                let mut controllers = self.controllers.borrow_mut();
                // if the controllerd *were* strobing, store the state
                // if strobing is enabled, reads will themselves update the out_buffer
                // only when strobing is disabled must the out_buffers be updated here
                if controllers.strobing {
                    controllers.out_buffer_1 = controllers.input_1.to_byte();
                    controllers.out_buffer_2 = controllers.input_2.to_byte();
                }
                controllers.strobing = (val & 1) != 0;
            },
            0x4017 => apu_stub_marker(),
            _ => ()
        }
    }
}

impl PaletteRAM {
    fn read(&self, addr: u8) -> u8 {
        let result = self.data[PaletteRAM::map_palette_addr(addr)];
        if self.grayscale {result & 0x30} else {result}
    }

    fn write(&mut self, addr: u8, val: u8) {
        self.data[PaletteRAM::map_palette_addr(addr)] = val & 0b111111;
    }

    fn map_palette_addr(addr: u8) -> usize {
        // if the address refers to the first entry inside a palette
        // which always has the first two bits clear
        (if (addr & 0x3) == 0 {
            // then we do not make a distrinction between sprite and background
            // palettes, which are seperated by 0x10
            addr & 0xF
        } else {
            // otherwise, find the index in the palette as normal, given
            // that the size of the palette RAM is 0x20
            addr & 0x1F
        }) as usize
    }
}

impl MemDev {
    fn read(self: &MemDev, addr: u16, open_bus: u8) -> u8 {
        match self {
            MemDev::RAM { dev } 
                => dev.bytes[(addr & dev.mask) as usize],
            MemDev::OpenBus => open_bus,
            MemDev::ROM { dev }
                => dev.bytes[(addr & dev.mask) as usize],
            MemDev::PPURegisters { ppu }
                => ppu.borrow_mut().handle_register_read(addr),
            MemDev::IORegisters { dev }
                => dev.read(addr, open_bus),
            MemDev::PaletteRAM { palette }
                => palette.borrow().read(addr as u8),
            MemDev::Log => {
                println!("read {addr:0>4X}");
                0
            }
        }
    }

    fn write(self: &mut MemDev, addr: u16, val: u8) {
        match self {
            MemDev::RAM { dev }
                => dev.bytes[(addr & dev.mask) as usize] = val,
            MemDev::PPURegisters { ppu }
                => ppu.borrow_mut().handle_register_write(addr, val),
            MemDev::IORegisters { dev }
                => dev.write(addr, val),
            MemDev::PaletteRAM { palette }
                => palette.borrow_mut().write(addr as u8, val),
            MemDev::Log => println!("write {val:0>2X} to {addr:0>4X}"),
            _ => ()
        }
    }
}

impl<const N: usize> MemMap<N> {
    fn empty() -> MemMap<N> {
        MemMap {
            devs: vec![MemDev::OpenBus],
            mapping: [0; N],
            last_read: 0
        }
    }

    fn place_dev<T: Iterator<Item = u16>>(self: &mut MemMap<N>, dev: MemDev, span: T) {
        self.devs.push(dev);
        let dev_i = (self.devs.len() - 1) as u8;
        for i in span {
            self.mapping[i as usize] = dev_i;
        }
    }

    fn get_dev<T: Into<u16> + Copy>(self: &MemMap<N>, addr: T) -> &MemDev {
        &self.devs[self.mapping[(addr.into() as usize) % N] as usize]
    }

    fn get_dev_mut<T: Into<u16> + Copy>(self: &mut MemMap<N>, addr: T) -> &mut MemDev {
        &mut self.devs[self.mapping[(addr.into() as usize) % N] as usize]
    }

    fn _load_u8<T: Into<u16> + Copy>(self: &MemMap<N>, addr: T) -> u8 {
        self.get_dev(addr).read(addr.into(), self.last_read)
    }

    fn load_u8<T: Into<u16> + Copy>(self: &mut MemMap<N>, addr: T) -> u8 {
        let val = self._load_u8(addr);
        self.last_read = val;
        val
    }

    fn store_u8<T: Into<u16> + Copy>(self: &mut MemMap<N>, addr: T, val: u8) {
        self.get_dev_mut(addr).write(addr.into(), val);
    }

    fn dump(self: &MemMap<N>, from: usize, to: usize) {
        if from > to {
            panic!("'from' must be less than or equal to 'to'");
        }
        if to >= N {
            panic!("'to' out of bounds")
        }
        let start = from & !0xF;
        let end = (to & !0xF) + 0x10;
        for i in start..end {
            if (i & 0xF) == 0 {
                if i != start {
                    print!("\n");
                }
                print!("{i:0>4X}:");
            }
            if i >= from && i <= to {
                let byte = self._load_u8(i as u16);
                print!(" {byte:0>2X}");
            } else {
                print!("   ");
            }
        }
        print!("\n");
    }

    fn bulk_write(self: &mut MemMap<N>, start: usize, data: &[u8]) {
        for i in 0..data.len() {
            self.store_u8((i+start) as u16, data[i]);
        }
    }

    fn load_u16(self: &mut MemMap<N>, addr: u16) -> u16 {
        self.load_u8(addr) as u16
            | ((self.load_u8(addr.wrapping_add(1)) as u16) << 8)
    }

    fn store_u16(self: &mut MemMap<N>, addr: u16, val: u16) {
        self.store_u8(addr, val as u8);
        self.store_u8(addr.wrapping_add(1), (val >> 8) as u8);
    }

    fn load_u16_zeropage(self: &mut MemMap<N>, addr: u8) -> u16 {
        self.load_u8(addr) as u16
            | ((self.load_u8(addr.wrapping_add(1)) as u16) << 8)
    }

    fn store_u16_zeropage(self: &mut MemMap<N>, addr: u8, val: u16) {
        self.store_u8(addr, val as u8);
        self.store_u8(addr.wrapping_add(1), (val >> 8) as u8);
    }
}

impl Addressing {
    fn get_size(self: Addressing) -> u16 {
        match self {
            Addressing::Implied => 0,
            Addressing::Accumulator => 0,
            Addressing::Immediate => 1,
            Addressing::Absolute => 2,
            Addressing::AbsoluteX => 2,
            Addressing::AbsoluteY => 2,
            Addressing::ZeroPage => 1,
            Addressing::ZeroPageX => 1,
            Addressing::ZeroPageY => 1,
            Addressing::Relative => 1,
            Addressing::IndexedIndirectX => 1,
            Addressing::IndirectIndexedY => 1,
            Addressing::JMPIndirect => 2,
        }
    }
}

impl fmt::Display for Opcode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

impl fmt::Display for Operand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Operand::None => write!(f, ""),
            Operand::Accumulator => write!(f, "A"),
            Operand::Immediate { value } => write!(f, "#${value:0>2X}"),
            Operand::Absolute { addr } => write!(f, "${addr:0>4X}"),
            Operand::AbsoluteX { base } => write!(f, "${base:0>4X},X"),
            Operand::AbsoluteY { base } => write!(f, "${base:0>4X},Y"),
            Operand::ZeroPage { addr } => write!(f, "${addr:0>2X}"),
            Operand::ZeroPageX { base } => write!(f, "${base:0>2X},X"),
            Operand::ZeroPageY { base } => write!(f, "${base:0>2X},Y"),
            Operand::JMPIndirect { ptr } => write!(f, "(${ptr:0>4X})"),
            Operand::IndirectIndexedY { src } => write!(f, "(${src:0>2X}),Y"),
            Operand::Relative { offset } => write!(f, "REL={offset}"),
            _ => write!(f, "{:?}", self)
        }
    }
}

impl fmt::Display for Instruction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.opcode, self.operand)
    }
}

#[cfg(feature = "instr_log")]
impl fmt::Debug for InstrLogItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at {:0>4X}", self.instruction, self.addr)
    }
}

impl Opinfo {
    fn new(opcode: Opcode, addressing: Addressing, cycles: u64) -> Opinfo {
        Opinfo { opcode, addressing, cycles }
    }
}

fn opcode_has_cross_penalty(opcode: Opcode) -> bool {
    match opcode {
        Opcode::ADC => true,
        Opcode::AND => true,
        Opcode::CMP => true,
        Opcode::EOR => true,
        Opcode::LDA => true,
        Opcode::LDX => true,
        Opcode::LDY => true,
        Opcode::ORA => true,
        Opcode::SBC => true,
        _ => false
    }
}

fn decode_opcode(h: u8) -> Opinfo {
    match h {
        0x00 => Opinfo::new(Opcode::BRK, Addressing::Implied, 7),
        0x01 => Opinfo::new(Opcode::ORA, Addressing::IndexedIndirectX, 6),
        0x05 => Opinfo::new(Opcode::ORA, Addressing::ZeroPage, 3),
        0x06 => Opinfo::new(Opcode::ASL, Addressing::ZeroPage, 5),
        0x08 => Opinfo::new(Opcode::PHP, Addressing::Implied, 3),
        0x09 => Opinfo::new(Opcode::ORA, Addressing::Immediate, 2),
        0x0A => Opinfo::new(Opcode::ASL, Addressing::Accumulator, 2),
        0x0D => Opinfo::new(Opcode::ORA, Addressing::Absolute, 4),
        0x0E => Opinfo::new(Opcode::ASL, Addressing::Absolute, 6),
        0x10 => Opinfo::new(Opcode::BPL, Addressing::Relative, 2),
        0x11 => Opinfo::new(Opcode::ORA, Addressing::IndirectIndexedY, 5),
        0x15 => Opinfo::new(Opcode::ORA, Addressing::ZeroPageX, 4),
        0x16 => Opinfo::new(Opcode::ASL, Addressing::ZeroPageX, 6),
        0x18 => Opinfo::new(Opcode::CLC, Addressing::Implied, 2),
        0x19 => Opinfo::new(Opcode::ORA, Addressing::AbsoluteY, 4),
        0x1D => Opinfo::new(Opcode::ORA, Addressing::AbsoluteX, 4),
        0x1E => Opinfo::new(Opcode::ASL, Addressing::AbsoluteX, 7),
        0x20 => Opinfo::new(Opcode::JSR, Addressing::Absolute, 6),
        0x21 => Opinfo::new(Opcode::AND, Addressing::IndexedIndirectX, 6),
        0x24 => Opinfo::new(Opcode::BIT, Addressing::ZeroPage, 3),
        0x25 => Opinfo::new(Opcode::AND, Addressing::ZeroPage, 3),
        0x26 => Opinfo::new(Opcode::ROL, Addressing::ZeroPage, 5),
        0x28 => Opinfo::new(Opcode::PLP, Addressing::Implied, 4),
        0x29 => Opinfo::new(Opcode::AND, Addressing::Immediate, 2),
        0x2A => Opinfo::new(Opcode::ROL, Addressing::Accumulator, 2),
        0x2C => Opinfo::new(Opcode::BIT, Addressing::Absolute, 4),
        0x2D => Opinfo::new(Opcode::AND, Addressing::Absolute, 4),
        0x2E => Opinfo::new(Opcode::ROL, Addressing::Absolute, 6),
        0x30 => Opinfo::new(Opcode::BMI, Addressing::Relative, 2),
        0x31 => Opinfo::new(Opcode::AND, Addressing::IndirectIndexedY, 5),
        0x35 => Opinfo::new(Opcode::AND, Addressing::ZeroPageX, 4),
        0x36 => Opinfo::new(Opcode::ROL, Addressing::ZeroPageX, 6),
        0x38 => Opinfo::new(Opcode::SEC, Addressing::Implied, 2),
        0x39 => Opinfo::new(Opcode::AND, Addressing::AbsoluteY, 4),
        0x3D => Opinfo::new(Opcode::AND, Addressing::AbsoluteX, 4),
        0x3E => Opinfo::new(Opcode::ROL, Addressing::AbsoluteX, 7),
        0x40 => Opinfo::new(Opcode::RTI, Addressing::Implied, 6),
        0x41 => Opinfo::new(Opcode::EOR, Addressing::IndexedIndirectX, 6),
        0x45 => Opinfo::new(Opcode::EOR, Addressing::ZeroPage, 3),
        0x46 => Opinfo::new(Opcode::LSR, Addressing::ZeroPage, 5),
        0x48 => Opinfo::new(Opcode::PHA, Addressing::Implied, 3),
        0x49 => Opinfo::new(Opcode::EOR, Addressing::Immediate, 2),
        0x4A => Opinfo::new(Opcode::LSR, Addressing::Accumulator, 2),
        0x4C => Opinfo::new(Opcode::JMP, Addressing::Absolute, 3),
        0x4D => Opinfo::new(Opcode::EOR, Addressing::Absolute, 4),
        0x4E => Opinfo::new(Opcode::LSR, Addressing::Absolute, 6),
        0x50 => Opinfo::new(Opcode::BVC, Addressing::Relative, 2),
        0x51 => Opinfo::new(Opcode::EOR, Addressing::IndirectIndexedY, 5),
        0x55 => Opinfo::new(Opcode::EOR, Addressing::ZeroPageX, 4),
        0x56 => Opinfo::new(Opcode::LSR, Addressing::ZeroPageX, 6),
        0x58 => Opinfo::new(Opcode::CLI, Addressing::Implied, 2),
        0x59 => Opinfo::new(Opcode::EOR, Addressing::AbsoluteY, 4),
        0x5D => Opinfo::new(Opcode::EOR, Addressing::AbsoluteX, 4),
        0x5E => Opinfo::new(Opcode::LSR, Addressing::AbsoluteX, 7),
        0x60 => Opinfo::new(Opcode::RTS, Addressing::Implied, 6),
        0x61 => Opinfo::new(Opcode::ADC, Addressing::IndexedIndirectX, 6),
        0x65 => Opinfo::new(Opcode::ADC, Addressing::ZeroPage, 3),
        0x66 => Opinfo::new(Opcode::ROR, Addressing::ZeroPage, 5),
        0x68 => Opinfo::new(Opcode::PLA, Addressing::Implied, 4),
        0x69 => Opinfo::new(Opcode::ADC, Addressing::Immediate, 2),
        0x6A => Opinfo::new(Opcode::ROR, Addressing::Accumulator, 2),
        0x6C => Opinfo::new(Opcode::JMP, Addressing::JMPIndirect, 5),
        0x6D => Opinfo::new(Opcode::ADC, Addressing::Absolute, 4),
        0x6E => Opinfo::new(Opcode::ROR, Addressing::Absolute, 6),
        0x70 => Opinfo::new(Opcode::BVS, Addressing::Relative, 2),
        0x71 => Opinfo::new(Opcode::ADC, Addressing::IndirectIndexedY, 5),
        0x75 => Opinfo::new(Opcode::ADC, Addressing::ZeroPageX, 4),
        0x76 => Opinfo::new(Opcode::ROR, Addressing::ZeroPageX, 6),
        0x78 => Opinfo::new(Opcode::SEI, Addressing::Implied, 2),
        0x79 => Opinfo::new(Opcode::ADC, Addressing::AbsoluteY, 4),
        0x7D => Opinfo::new(Opcode::ADC, Addressing::AbsoluteX, 4),
        0x7E => Opinfo::new(Opcode::ROR, Addressing::AbsoluteX, 7),
        0x81 => Opinfo::new(Opcode::STA, Addressing::IndexedIndirectX, 6),
        0x84 => Opinfo::new(Opcode::STY, Addressing::ZeroPage, 3),
        0x85 => Opinfo::new(Opcode::STA, Addressing::ZeroPage, 3),
        0x86 => Opinfo::new(Opcode::STX, Addressing::ZeroPage, 3),
        0x88 => Opinfo::new(Opcode::DEY, Addressing::Implied, 2),
        0x8A => Opinfo::new(Opcode::TXA, Addressing::Implied, 2),
        0x8C => Opinfo::new(Opcode::STY, Addressing::Absolute, 4),
        0x8D => Opinfo::new(Opcode::STA, Addressing::Absolute, 4),
        0x8E => Opinfo::new(Opcode::STX, Addressing::Absolute, 4),
        0x90 => Opinfo::new(Opcode::BCC, Addressing::Relative, 2),
        0x91 => Opinfo::new(Opcode::STA, Addressing::IndirectIndexedY, 6),
        0x94 => Opinfo::new(Opcode::STY, Addressing::ZeroPageX, 4),
        0x95 => Opinfo::new(Opcode::STA, Addressing::ZeroPageX, 4),
        0x96 => Opinfo::new(Opcode::STX, Addressing::ZeroPageY, 4),
        0x98 => Opinfo::new(Opcode::TYA, Addressing::Implied, 2),
        0x99 => Opinfo::new(Opcode::STA, Addressing::AbsoluteY, 5),
        0x9A => Opinfo::new(Opcode::TXS, Addressing::Implied, 2),
        0x9D => Opinfo::new(Opcode::STA, Addressing::AbsoluteX, 5),
        0xA0 => Opinfo::new(Opcode::LDY, Addressing::Immediate, 2),
        0xA1 => Opinfo::new(Opcode::LDA, Addressing::IndexedIndirectX, 6),
        0xA2 => Opinfo::new(Opcode::LDX, Addressing::Immediate, 2),
        0xA4 => Opinfo::new(Opcode::LDY, Addressing::ZeroPage, 3),
        0xA5 => Opinfo::new(Opcode::LDA, Addressing::ZeroPage, 3),
        0xA6 => Opinfo::new(Opcode::LDX, Addressing::ZeroPage, 3),
        0xA8 => Opinfo::new(Opcode::TAY, Addressing::Implied, 2),
        0xA9 => Opinfo::new(Opcode::LDA, Addressing::Immediate, 2),
        0xAA => Opinfo::new(Opcode::TAX, Addressing::Implied, 2),
        0xAC => Opinfo::new(Opcode::LDY, Addressing::Absolute, 4),
        0xAD => Opinfo::new(Opcode::LDA, Addressing::Absolute, 4),
        0xAE => Opinfo::new(Opcode::LDX, Addressing::Absolute, 4),
        0xB0 => Opinfo::new(Opcode::BCS, Addressing::Relative, 2),
        0xB1 => Opinfo::new(Opcode::LDA, Addressing::IndirectIndexedY, 5),
        0xB4 => Opinfo::new(Opcode::LDY, Addressing::ZeroPageX, 4),
        0xB5 => Opinfo::new(Opcode::LDA, Addressing::ZeroPageX, 4),
        0xB6 => Opinfo::new(Opcode::LDX, Addressing::ZeroPageY, 4),
        0xB8 => Opinfo::new(Opcode::CLV, Addressing::Implied, 2),
        0xB9 => Opinfo::new(Opcode::LDA, Addressing::AbsoluteY, 4),
        0xBA => Opinfo::new(Opcode::TSX, Addressing::Implied, 2),
        0xBC => Opinfo::new(Opcode::LDY, Addressing::AbsoluteX, 4),
        0xBD => Opinfo::new(Opcode::LDA, Addressing::AbsoluteX, 4),
        0xBE => Opinfo::new(Opcode::LDX, Addressing::AbsoluteY, 4),
        0xC0 => Opinfo::new(Opcode::CPY, Addressing::Immediate, 2),
        0xC1 => Opinfo::new(Opcode::CMP, Addressing::IndexedIndirectX, 6),
        0xC4 => Opinfo::new(Opcode::CPY, Addressing::ZeroPage, 3),
        0xC5 => Opinfo::new(Opcode::CMP, Addressing::ZeroPage, 3),
        0xC6 => Opinfo::new(Opcode::DEC, Addressing::ZeroPage, 5),
        0xC8 => Opinfo::new(Opcode::INY, Addressing::Implied, 2),
        0xC9 => Opinfo::new(Opcode::CMP, Addressing::Immediate, 2),
        0xCA => Opinfo::new(Opcode::DEX, Addressing::Implied, 2),
        0xCC => Opinfo::new(Opcode::CPY, Addressing::Absolute, 4),
        0xCD => Opinfo::new(Opcode::CMP, Addressing::Absolute, 4),
        0xCE => Opinfo::new(Opcode::DEC, Addressing::Absolute, 6),
        0xD0 => Opinfo::new(Opcode::BNE, Addressing::Relative, 2),
        0xD1 => Opinfo::new(Opcode::CMP, Addressing::IndirectIndexedY, 5),
        0xD5 => Opinfo::new(Opcode::CMP, Addressing::ZeroPageX, 4),
        0xD6 => Opinfo::new(Opcode::DEC, Addressing::ZeroPageX, 6),
        0xD8 => Opinfo::new(Opcode::CLD, Addressing::Implied, 2),
        0xD9 => Opinfo::new(Opcode::CMP, Addressing::AbsoluteY, 4),
        0xDD => Opinfo::new(Opcode::CMP, Addressing::AbsoluteX, 4),
        0xDE => Opinfo::new(Opcode::DEC, Addressing::AbsoluteX, 7),
        0xE0 => Opinfo::new(Opcode::CPX, Addressing::Immediate, 2),
        0xE1 => Opinfo::new(Opcode::SBC, Addressing::IndexedIndirectX, 6),
        0xE4 => Opinfo::new(Opcode::CPX, Addressing::ZeroPage, 3),
        0xE5 => Opinfo::new(Opcode::SBC, Addressing::ZeroPage, 3),
        0xE6 => Opinfo::new(Opcode::INC, Addressing::ZeroPage, 5),
        0xE8 => Opinfo::new(Opcode::INX, Addressing::Implied, 2),
        0xE9 => Opinfo::new(Opcode::SBC, Addressing::Immediate, 2),
        0xEA => Opinfo::new(Opcode::NOP, Addressing::Implied, 2),
        0xEC => Opinfo::new(Opcode::CPX, Addressing::Absolute, 4),
        0xED => Opinfo::new(Opcode::SBC, Addressing::Absolute, 4),
        0xEE => Opinfo::new(Opcode::INC, Addressing::Absolute, 6),
        0xF0 => Opinfo::new(Opcode::BEQ, Addressing::Relative, 2),
        0xF1 => Opinfo::new(Opcode::SBC, Addressing::IndirectIndexedY, 5),
        0xF5 => Opinfo::new(Opcode::SBC, Addressing::ZeroPageX, 4),
        0xF6 => Opinfo::new(Opcode::INC, Addressing::ZeroPageX, 6),
        0xF8 => Opinfo::new(Opcode::SED, Addressing::Implied, 2),
        0xF9 => Opinfo::new(Opcode::SBC, Addressing::AbsoluteY, 4),
        0xFD => Opinfo::new(Opcode::SBC, Addressing::AbsoluteX, 4),
        0xFE => Opinfo::new(Opcode::INC, Addressing::AbsoluteX, 7),
        // _ => panic!("Invalid opcode {h}")
        _ => {
            println!("Ignoring invalid opcode {h}");
            Opinfo::new(Opcode::NOP, Addressing::Implied, 2)
        }
    }
}

fn is_page_cross(a: u16, b: u16) -> bool {
    ((a ^ b) >> 8) != 0
}

impl CPU {
    fn init_pc(self: &mut CPU) {
        self.registers.pc = self.memory.load_u16(0xFFFCu16);
    }

    fn decode_operand(self: &mut CPU, addressing: Addressing) -> Operand {
        let val_u8 = self.memory.load_u8(self.registers.pc);
        let val_u16 = self.memory.load_u16(self.registers.pc);
        match addressing {
            Addressing::Implied => Operand::None,
            Addressing::Accumulator => Operand::Accumulator,
            Addressing::Immediate => Operand::Immediate {value: val_u8},
            Addressing::Absolute => Operand::Absolute {addr: val_u16},
            Addressing::AbsoluteX => Operand::AbsoluteX {base: val_u16},
            Addressing::AbsoluteY => Operand::AbsoluteY {base: val_u16},
            Addressing::ZeroPage => Operand::ZeroPage {addr: val_u8},
            Addressing::ZeroPageX => Operand::ZeroPageX {base: val_u8},
            Addressing::ZeroPageY => Operand::ZeroPageY {base: val_u8},
            Addressing::Relative => Operand::Relative {offset: val_u8 as i8},
            Addressing::IndexedIndirectX => Operand::IndexedIndirectX {base: val_u8},
            Addressing::IndirectIndexedY => Operand::IndirectIndexedY {src: val_u8},
            Addressing::JMPIndirect => Operand::JMPIndirect {ptr: val_u16},
        }
    }

    fn decode_instruction(self: &mut CPU) -> Instruction {
        let opcode_num = self.memory.load_u8(self.registers.pc);
        self.registers.pc = self.registers.pc.wrapping_add(1);
        let opinfo = decode_opcode(opcode_num);
        let operand = self.decode_operand(opinfo.addressing);
        self.registers.pc = self.registers.pc.wrapping_add(opinfo.addressing.get_size());
        Instruction {opcode: opinfo.opcode, operand, cycles: opinfo.cycles}
    }

    fn resolve_operand(self: &mut CPU, operand: Operand) -> ResolvedOperand {
        match operand {
            Operand::None => ResolvedOperand::None,
            Operand::Accumulator => ResolvedOperand::Accumulator,
            Operand::Immediate { value } => ResolvedOperand::Immediate { value },
            Operand::Absolute { addr }
                => ResolvedOperand::Pointer { addr, page_cross: false },
            Operand::AbsoluteX { base } => {
                let addr = base.wrapping_add(self.registers.x as u16);
                ResolvedOperand::Pointer {
                    addr, page_cross: is_page_cross(base, addr)
                }
            },
            Operand::AbsoluteY { base } => {
                let addr = base.wrapping_add(self.registers.y as u16);
                ResolvedOperand::Pointer {
                    addr, page_cross: is_page_cross(base, addr)
                }
            },
            Operand::ZeroPage { addr }
                => ResolvedOperand::Pointer { addr: addr as u16, page_cross: false },
            Operand::ZeroPageX { base } => ResolvedOperand::Pointer {
                addr: base.wrapping_add(self.registers.x) as u16, page_cross: false
            },
            Operand::ZeroPageY { base } => ResolvedOperand::Pointer {
                addr: base.wrapping_add(self.registers.y) as u16, page_cross: false
            },
            Operand::Relative { offset } => ResolvedOperand::Relative { offset },
            Operand::IndexedIndirectX { base } => ResolvedOperand::Pointer {
                addr: self.memory.load_u16_zeropage(base.wrapping_add(self.registers.x)),
                page_cross: false
            },
            Operand::IndirectIndexedY { src } => {
                let base = self.memory.load_u16_zeropage(src);
                let addr = base.wrapping_add(self.registers.y as u16);
                ResolvedOperand::Pointer {
                    addr, page_cross: is_page_cross(base, addr)
                }
            },
            Operand::JMPIndirect { ptr } => ResolvedOperand::JMPIndirect { ptr }
        }
    }

    fn load_operand(self: &mut CPU, operand: ResolvedOperand) -> u8 {
        match operand {
            ResolvedOperand::Accumulator => self.registers.a,
            ResolvedOperand::Immediate { value } => value,
            ResolvedOperand::Pointer { addr, .. } => self.memory.load_u8(addr),
            _ => panic!("Cannot load from {operand:?}")
        }
    }

    fn store_to_operand(self: &mut CPU, operand: ResolvedOperand, val: u8) {
        match operand {
            ResolvedOperand::Accumulator => self.registers.a = val,
            ResolvedOperand::Pointer { addr, .. } => self.memory.store_u8(addr, val),
            _ => panic!("Cannot store to {operand:?}")
        }
    }

    fn push_u8(self: &mut CPU, val: u8) {
        self.memory.store_u8(self.registers.s as u16 | 0x100, val);
        self.registers.s = self.registers.s.wrapping_sub(1);
    }

    fn pop_u8(self: &mut CPU) -> u8 {
        self.registers.s = self.registers.s.wrapping_add(1);
        self.memory.load_u8(self.registers.s as u16 | 0x100)
    }

    fn push_u16(self: &mut CPU, val: u16) {
        self.push_u8((val >> 8) as u8);
        self.push_u8(val as u8);
    }

    fn pop_u16(self: &mut CPU) -> u16 {
        self.pop_u8() as u16 | ((self.pop_u8() as u16) << 8)
    }

    fn do_branch(self: &mut CPU, operand: ResolvedOperand) {
        // branching takes one extra cycle
        self.cycles += 1;
        let new_pc = self.registers.pc.wrapping_add(match operand {
            ResolvedOperand::Relative { offset } => offset,
            _ => panic!("Relative operand required for branch")
        } as i16 as u16);
        // branching to a new page also takes an extra cycle
        if is_page_cross(self.registers.pc, new_pc) {
            self.cycles += 1;
        }
        self.registers.pc = new_pc;
    }

    fn trigger_interrupt(self: &mut CPU, interrupt_type: InterruptType) {
        if matches!(interrupt_type, InterruptType::IRQ) && self.registers.p.i {
            return;
        }
        self.push_u16(self.registers.pc);
        let b_bit = matches!(interrupt_type, InterruptType::BRK);
        self.push_u8(self.registers.p.to_byte(b_bit));
        self.registers.p.i = true;
        let addr = if let InterruptType::NMI = interrupt_type
            {0xFFFAu16} else {0xFFFEu16};
        self.registers.pc = self.memory.load_u16(addr);
    }

    fn execute_instruction(self: &mut CPU, instruction: Instruction) {
        let operand = self.resolve_operand(instruction.operand);
        self.cycles += instruction.cycles;
        if let ResolvedOperand::Pointer { page_cross, .. } = operand {
            if page_cross && opcode_has_cross_penalty(instruction.opcode) {
                self.cycles += 1;
            }
        }
        match instruction.opcode {
            Opcode::BRK => {
                self.registers.pc = self.registers.pc.wrapping_add(1);
                self.trigger_interrupt(InterruptType::BRK);
            },
            Opcode::ORA => {
                self.registers.a |= self.load_operand(operand);
                self.registers.p.update_zn(self.registers.a);
            },
            Opcode::ASL => {
                let mut val = self.load_operand(operand);
                self.registers.p.c = (val & 0x80) != 0;
                self.store_to_operand(operand, val);
                val <<= 1;
                self.store_to_operand(operand, val);
                self.registers.p.update_zn(val);
            },
            Opcode::PHP => self.push_u8(self.registers.p.to_byte(/*B: */true)),
            Opcode::BPL => {
                if !self.registers.p.n {
                    self.do_branch(operand);
                }
            },
            Opcode::CLC => self.registers.p.c = false,
            Opcode::JSR => {
                self.push_u16(self.registers.pc.wrapping_sub(1));
                self.registers.pc = match operand {
                    ResolvedOperand::Pointer { addr, .. } => addr,
                    _ => panic!("JSR requires pointer operand, not {operand:?}")
                };
            },
            Opcode::AND => {
                self.registers.a &= self.load_operand(operand);
                self.registers.p.update_zn(self.registers.a);
            },
            Opcode::BIT => {
                let val = self.load_operand(operand);
                self.registers.p.z = (val & self.registers.a) == 0;
                self.registers.p.v = (val & 0x40) != 0;
                self.registers.p.n = (val & 0x80) != 0;
            },
            Opcode::ROL => {
                let mut val = self.load_operand(operand);
                let old_c = self.registers.p.c;
                self.registers.p.c = (val & 0x80) != 0;
                self.store_to_operand(operand, val);
                val = (val << 1) | if old_c {1} else {0};
                self.store_to_operand(operand, val);
                self.registers.p.update_zn(val);
            },
            Opcode::PLP => self.registers.p = Flags::from_byte(self.pop_u8()),
            Opcode::BMI => {
                if self.registers.p.n {
                    self.do_branch(operand);
                }
            },
            Opcode::SEC => self.registers.p.c = true,
            Opcode::RTI => {
                self.registers.p = Flags::from_byte(self.pop_u8());
                self.registers.pc = self.pop_u16();
            },
            Opcode::EOR => {
                self.registers.a ^= self.load_operand(operand);
                self.registers.p.update_zn(self.registers.a);
            },
            Opcode::LSR => {
                let mut val = self.load_operand(operand);
                self.registers.p.c = (val & 1) != 0;
                self.store_to_operand(operand, val);
                val >>= 1;
                self.store_to_operand(operand, val);
                self.registers.p.update_zn(val);
            },
            Opcode::PHA => self.push_u8(self.registers.a),
            Opcode::JMP => {
                self.registers.pc = match operand {
                    ResolvedOperand::Pointer { addr, .. } => addr,
                    ResolvedOperand::JMPIndirect { ptr } => {
                        let low = self.memory.load_u8(ptr);
                        let high = self.memory.load_u8(if (ptr & 0xFF) == 0xFF {
                            ptr & !0xFF
                        } else {
                            ptr + 1
                        });
                        low as u16 | ((high as u16) << 8)
                    },
                    _ => panic!("Invalid operand for JMP {operand:?}")
                }
            },
            Opcode::BVC => {
                if !self.registers.p.v {
                    self.do_branch(operand);
                }
            },
            Opcode::CLI => self.registers.p.i = false,
            Opcode::RTS => self.registers.pc = self.pop_u16().wrapping_add(1),
            Opcode::ADC => {
                let o1 = self.registers.a;
                let o2 = self.load_operand(operand);
                let (v1, carry1) = o1.overflowing_add(o2);
                let (v2, carry2) = v1.overflowing_add(if self.registers.p.c {1} else {0});
                self.registers.a = v2;
                self.registers.p.c = carry1 || carry2;
                self.registers.p.v = ((v2 ^ o1) & (v2 ^ o2) & 0x80) != 0;
                self.registers.p.update_zn(v2);
            },
            Opcode::ROR => {
                let mut val = self.load_operand(operand);
                let old_c = self.registers.p.c;
                self.registers.p.c = (val & 1) != 0;
                self.store_to_operand(operand, val);
                val = (val >> 1) | if old_c {0x80} else {0};
                self.store_to_operand(operand, val);
                self.registers.p.update_zn(val);
            },
            Opcode::PLA => {
                self.registers.a = self.pop_u8();
                self.registers.p.update_zn(self.registers.a);
            },
            Opcode::BVS => {
                if self.registers.p.v {
                    self.do_branch(operand);
                }
            },
            Opcode::SEI => self.registers.p.i = true,
            Opcode::STA => self.store_to_operand(operand, self.registers.a),
            Opcode::STY => self.store_to_operand(operand, self.registers.y),
            Opcode::STX => self.store_to_operand(operand, self.registers.x),
            Opcode::DEY => {
                let y = self.registers.y.wrapping_sub(1);
                self.registers.y = y;
                self.registers.p.update_zn(y);
            },
            Opcode::TXA => {
                self.registers.a = self.registers.x;
                self.registers.p.update_zn(self.registers.a);
            },
            Opcode::BCC => {
                if !self.registers.p.c {
                    self.do_branch(operand);
                }
            },
            Opcode::TYA => {
                let y = self.registers.y;
                self.registers.a = y;
                self.registers.p.update_zn(y);
            },
            Opcode::TXS => self.registers.s = self.registers.x,
            Opcode::LDY => {
                self.registers.y = self.load_operand(operand);
                self.registers.p.update_zn(self.registers.y);
            },
            Opcode::LDA => {
                self.registers.a = self.load_operand(operand);
                self.registers.p.update_zn(self.registers.a);
            },
            Opcode::LDX => {
                self.registers.x = self.load_operand(operand);
                self.registers.p.update_zn(self.registers.x);
            },
            Opcode::TAY => {
                self.registers.y = self.registers.a;
                self.registers.p.update_zn(self.registers.y);
            },
            Opcode::TAX => {
                self.registers.x = self.registers.a;
                self.registers.p.update_zn(self.registers.x);
            },
            Opcode::BCS => {
                if self.registers.p.c {
                    self.do_branch(operand);
                }
            },
            Opcode::CLV => self.registers.p.v = false,
            Opcode::TSX => {
                self.registers.x = self.registers.s;
                self.registers.p.update_zn(self.registers.x);
            },
            Opcode::CPY => {
                let (val, carry) = self.registers.y.overflowing_sub(self.load_operand(operand));
                self.registers.p.c = !carry;
                self.registers.p.update_zn(val);
            },
            Opcode::CMP => {
                let (val, carry) = self.registers.a.overflowing_sub(self.load_operand(operand));
                self.registers.p.c = !carry;
                self.registers.p.update_zn(val);
            },
            Opcode::DEC => {
                let mut val = self.load_operand(operand);
                self.store_to_operand(operand, val);
                val = val.wrapping_sub(1);
                self.store_to_operand(operand, val);
                self.registers.p.update_zn(val);
            },
            Opcode::INY => {
                let y = self.registers.y.wrapping_add(1);
                self.registers.y = y;
                self.registers.p.update_zn(y);
            },
            Opcode::DEX => {
                let x = self.registers.x.wrapping_sub(1);
                self.registers.x = x;
                self.registers.p.update_zn(x);
            },
            Opcode::BNE => {
                if !self.registers.p.z {
                    self.do_branch(operand);
                }
            },
            Opcode::CLD => self.registers.p.d = false,
            Opcode::CPX => {
                let (val, carry) = self.registers.x.overflowing_sub(self.load_operand(operand));
                self.registers.p.c = !carry;
                self.registers.p.update_zn(val);
            },
            Opcode::SBC => {
                let o1 = self.registers.a;
                // the only difference between this and ADC is the bitwise NOT
                let o2 = !self.load_operand(operand);
                let (v1, carry1) = o1.overflowing_add(o2);
                let (v2, carry2) = v1.overflowing_add(if self.registers.p.c {1} else {0});
                self.registers.a = v2;
                self.registers.p.c = carry1 || carry2;
                self.registers.p.v = ((v2 ^ o1) & (v2 ^ o2) & 0x80) != 0;
                self.registers.p.update_zn(v2);
            },
            Opcode::INC => {
                let mut val = self.load_operand(operand);
                self.store_to_operand(operand, val);
                val = val.wrapping_add(1);
                self.store_to_operand(operand, val);
                self.registers.p.update_zn(val);
            },
            Opcode::INX => {
                let x = self.registers.x.wrapping_add(1);
                self.registers.x = x;
                self.registers.p.update_zn(x);
            },
            Opcode::NOP => (),
            Opcode::BEQ => {
                if self.registers.p.z {
                    self.do_branch(operand);
                }
            },
            Opcode::SED => self.registers.p.d = true,
        }
    }

    fn execute_next_instruction(self: &mut CPU, frame_count: u64) {
        let addr = self.registers.pc;
        // let cycles = self.cycles;

        let instruction = self.decode_instruction();
        
        #[cfg(feature = "instr_log")]
        {
            // should this be a ring buffer? yes
            // do I care? no
            self.instr_log.push(InstrLogItem { instruction, addr });
            if self.instr_log.len() > 10 {
                self.instr_log.remove(0);
            }
        }

        self.execute_instruction(instruction);

        // println!("{:0>4X}  {:<41} f{}      c{:<12} A:{:0>2X} X:{:0>2X} Y:{:0>2X}",
        //     addr, format!("{}", instruction), frame_count, cycles,
        //     self.registers.a, self.registers.x, self.registers.y);
    }

    fn pull_nmi(&mut self, on: bool) {
        if on && !self.last_nmi {
            self.trigger_interrupt(InterruptType::NMI);
        }
        self.last_nmi = on;
    }
}

impl ControllerInput {
    pub fn unpressed() -> ControllerInput {
        ControllerInput {
            up: false, down: false, left: false, right: false, a: false, b: false,
            select: false, start: false
        }
    }

    fn to_byte(&self) -> u8 {
        (if self.a {0x1} else {0}
            | if self.b {0x2} else {0}
            | if self.select {0x4} else {0}
            | if self.start {0x8} else {0}
            | if self.up {0x10} else {0}
            | if self.down {0x20} else {0}
            | if self.left {0x40} else {0}
            | if self.right {0x80} else {0})
    }
}

impl Default for Box<FrameOutput> {
    fn default() -> Self {
        Box::new(FrameOutput {picture: [0; FRAME_WIDTH * FRAME_HEIGHT]})
    }
}

impl State {
    pub fn initial_from_cartridge(cartridge: CartridgeInfo) -> Box<State> {
        let controllers = Rc::new(RefCell::new(Controllers {
            input_1: ControllerInput::unpressed(),
            input_2: ControllerInput::unpressed(),
            strobing: false,
            out_buffer_1: 0xFF,
            out_buffer_2: 0xFF,
        }));

        let mut ppu_memmap = PPUMemMap::empty();

        if cartridge.chr_rom.len() == 0 {
            let chr_ram = RAMMemDev::new(0x2000);
            ppu_memmap.place_dev(MemDev::RAM {dev: chr_ram}, 0x0..=0x1FFF);
        } else {
            let chr_rom = ROMMemDev::new(cartridge.chr_rom);
            ppu_memmap.place_dev(MemDev::ROM {dev: chr_rom}, 0x0..=0x1FFF);
        }
        
        let nametable1 = RAMMemDev::new(0x400);
        let nametable2 = RAMMemDev::new(0x400);
        match cartridge.nametable_mirroring {
            NametableMirroring::Horizontal => {
                ppu_memmap.place_dev( 
                    MemDev::RAM {dev: nametable1}, 0x2000..=0x27FF
                );
                ppu_memmap.place_dev(
                    MemDev::RAM {dev: nametable2}, 0x2800..=0x2FFF
                );
            },
            NametableMirroring::Vertical => {
                ppu_memmap.place_dev( 
                    MemDev::RAM {dev: nametable1},
                    (0x2000..=0x23FF).chain(0x2800..=0x2B77)
                );
                ppu_memmap.place_dev( 
                    MemDev::RAM {dev: nametable2}, 
                    (0x2400..=0x27FF).chain(0x2C00..=0x2FFF)
                );
            },
        }

        let palette = Rc::new(RefCell::new(
            PaletteRAM {data: [0; 0x20], grayscale: false}
        ));
        ppu_memmap.place_dev(MemDev::PaletteRAM {
            palette: Rc::clone(&palette)
        }, 0x3F00..=0x3FFF);

        let ppu = Rc::new(RefCell::new(PPU {
            io_latch: 0,
            
            left_8_background: false,
            left_8_sprites: false,
            render_background: false,
            render_sprites: false,
            emphasize_red: false,
            emphasize_green: false,
            emphasize_blue: false,

            vram_incr: VRAMIncr::Across,
            sprite_pattern_table: PatternTable::new(false),
            bg_pattern_table: PatternTable::new(false),
            sprite_height: SpriteHeight::Height8,
            enable_vblank_nmi: false,
            
            v: 0,
            t: 0,
            x: 0,
            w: false,

            sprite_overflow_flag: false,
            sprite_0_hit_flag: false,
            vblank_flag: false,

            oam: [0; 256],
            oam_addr: 0,
            oam_dma_request: Option::None,
            next_sprites: EvaluatedSprites::empty(),

            palette,

            memory: ppu_memmap,
            read_buffer: 0,
        }));

        let mut cpu_memmap = CPUMemMap::empty();
        let cpu_ram = RAMMemDev::new(0x800);
        cpu_memmap.place_dev(MemDev::RAM {dev: cpu_ram}, 0x0..=0x1FFF);

        let prg_rom = ROMMemDev::new(cartridge.prg_rom);
        cpu_memmap.place_dev(MemDev::ROM {dev: prg_rom}, 0x8000..=0xFFFF);

        cpu_memmap.place_dev(
            MemDev::PPURegisters {ppu: Rc::clone(&ppu)}, 0x2000..=0x3FFF
        );

        let io_registers = IORegistersMemDev {
            ppu: Rc::clone(&ppu),
            controllers: Rc::clone(&controllers),
        };
        cpu_memmap.place_dev(MemDev::IORegisters {dev: io_registers}, 0x4000..=0x401F);

        let mut state = Box::new(State {
            cpu: CPU {
                registers: Registers {
                    a: 0,
                    x: 0,
                    y: 0,
                    p: Flags {
                        c: false,
                        z: false,
                        i: false,
                        d: false,
                        n: false,
                        v: false,
                    },
                    s: 0xFD,
                    pc: 0,
                },
                memory: cpu_memmap,
                cycles: 0,
                last_nmi: false,
                #[cfg(feature = "instr_log")]
                instr_log: vec![],
            },
            ppu,
            controllers,
            master_cycles: 0,
            scanline: 0,
            frame_count: 0,
        });

        state.cpu.init_pc();

        state
    }

    fn update_oam_dma(self: &mut State) {
        let Some(oam_dma_addr_high) = self.ppu.borrow().oam_dma_request else {
            return;
        };

        let oam_dma_addr = (oam_dma_addr_high as u16) << 8;
        for i in 0..256 {
            let val = self.cpu.memory.load_u8(oam_dma_addr | i);
            self.cpu.memory.store_u8(0x2004u16, val);
        }
        self.ppu.borrow_mut().oam_dma_request = Option::None;

        self.cpu.cycles += 513;
    }

    fn update_nmi(&mut self) {
        let ppu = self.ppu.borrow();
        self.cpu.pull_nmi(ppu.vblank_flag && ppu.enable_vblank_nmi);
    }

    fn execute_instruction(&mut self) {
        self.update_nmi();
        self.cpu.execute_next_instruction(self.frame_count);
        self.update_oam_dma();
    }

    fn run_scanline(&mut self, scanline: usize) {
        if self.scanline != scanline {
            panic!("Expected scanline {} next, not scanline {}", self.scanline, scanline);
        }
        let mut scanline_dots = if self.frame_count % 2 == 1 && scanline == 261
            {340} else {341};
        let end_master_cycles = self.master_cycles + scanline_dots * 4;
        let end_cpu_cycles = end_master_cycles / 12;
        while self.cpu.cycles < end_cpu_cycles {
            self.execute_instruction();
        }
        self.master_cycles = end_master_cycles;
        self.scanline = (self.scanline + 1) % 262;
    }

    fn end_vblank(&mut self) {
        let mut ppu = self.ppu.borrow_mut();
        ppu.sprite_overflow_flag = false;
        ppu.sprite_0_hit_flag = false;
        ppu.vblank_flag = false;
    }

    fn draw_scanline(&mut self, output: &mut FrameOutput, y: usize) {
        let mut ppu = self.ppu.borrow_mut();

        let next_sprites = ppu.evaluate_sprites(y);
        let sprites = mem::replace(&mut ppu.next_sprites, next_sprites);

        if !ppu.render_sprites && !ppu.render_background {
            for x in 0..FRAME_WIDTH {
                output.picture[x + y * FRAME_WIDTH] = ppu.get_palette_color(
                    0, 0, false
                );
            }
            return;
        }

        // this technically occurs at dot 257 of the previous scanline
        ppu.v = (ppu.t & 0b000010000011111)
            | (ppu.v & 0b111101111100000);

        let mut fine_y = ppu.v >> 12;
        let mut coarse_y = (ppu.v >> 5) & 0b11111;
        let mut nametable_y_bit = ppu.v & 0b100000000000;

        for x in 0..FRAME_WIDTH {
            let mut fine_x = ppu.x;
            let mut coarse_x = ppu.v & 0b11111;
            let mut nametable_x_bit = ppu.v & 0b010000000000;

            let mut back_sprite_color = Option::None;
            let mut bg_color = Option::None;
            let mut front_sprite_color = Option::None;

            if ppu.render_background && (ppu.left_8_background || x >= 8) {
                let nametable_addr = nametable_x_bit | nametable_y_bit;
                let tile = ppu.get_tile(coarse_x, coarse_y, nametable_addr);
                let pattern_table = ppu.bg_pattern_table;
                let pattern_color = ppu.get_pattern_pixel(
                    tile.id, fine_x, fine_y, false, pattern_table
                );
                if pattern_color != 0 {
                    bg_color = Option::Some(ppu.get_palette_color(
                        tile.palette, pattern_color, false
                    ));
                }
            }

            if ppu.render_sprites && (ppu.left_8_sprites || x >= 8) && y > 0 {
                for (i, sprite) in sprites.sprites.iter().enumerate() {
                    let Some(pattern_color) = ppu.get_sprite_pixel(*sprite, x, y) else {
                        continue;
                    };
                    if pattern_color == 0 {
                        continue;
                    }
                    let color = ppu.get_palette_color(
                        sprite.palette, pattern_color, true
                    );
                    if sprite.behind_bg {
                        back_sprite_color = Some(color);
                    } else {
                        front_sprite_color = Some(color);
                    }
                    if (sprites.sprite_0_present && i == 0 && x < 255
                        && !matches!(bg_color, None)) {
                        ppu.sprite_0_hit_flag = true;
                    }
                    break;
                }
            }

            let mut final_color = front_sprite_color
                .or(bg_color)
                .or(back_sprite_color)
                .unwrap_or_else(|| ppu.get_palette_color(0, 0, false));
            output.picture[x + y * FRAME_WIDTH] = final_color;

            if fine_x == 7 {
                fine_x = 0;
                if coarse_x == 31 {
                    coarse_x = 0;
                    nametable_x_bit ^= 0b010000000000;
                } else {
                    coarse_x += 1;
                }
            } else {
                fine_x += 1;
            }

            ppu.v = (ppu.v & 0b111101111100000)
                | nametable_x_bit
                | coarse_x;
            ppu.x = fine_x;
        }

        if fine_y == 7 {
            fine_y = 0;
            if coarse_y == 29 {
                coarse_y = 0;
                nametable_y_bit ^= 0b100000000000;
            } else if coarse_y == 31 {
                coarse_y = 0;
            } else {
                coarse_y += 1;
            }
        } else {
            fine_y += 1;
        }

        // dot 256
        ppu.v = (ppu.v & 0b000010000011111)
            | (fine_y << 12)
            | nametable_y_bit
            | (coarse_y << 5);
    }

    fn run_frame(&mut self, output: &mut FrameOutput) {
        for y in 0..FRAME_HEIGHT {
            self.draw_scanline(output, y);
            
            // scanlines 0-239
            self.run_scanline(y);
        }

        self.run_scanline(240);

        self.ppu.borrow_mut().vblank_flag = true;

        // scanlines 241-260
        for scanline in 241..=260 {
            self.run_scanline(scanline);
        }

        self.end_vblank();

        // scanline -1/261
        self.run_scanline(261);

        self.ppu.borrow_mut().prerender();

        self.frame_count += 1;
    }
    
    pub fn to_next_frame(&mut self, input: FrameInput) -> Box<FrameOutput> {
        let mut controllers = self.controllers.borrow_mut();
        controllers.input_1 = input.controller_1;
        controllers.input_2 = input.controller_2;
        drop(controllers);


        let mut output = Box::default();

        self.run_frame(&mut output);

        output
    } 
}
