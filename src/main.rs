use std::fmt;

#[derive(Copy, Clone)]
struct Flags {
    c: bool,
    z: bool,
    i: bool,
    d: bool,
    v: bool,
    n: bool,
}

#[derive(Copy, Clone)]
struct Registers {
    a: u8,
    x: u8,
    y: u8,
    p: Flags,
    s: u8,
    pc: u16,
}

const MEMORY_SIZE: usize = 0x10000;

struct CPUMemory {
    bytes: [u8; MEMORY_SIZE]
}

struct CPU {
    registers: Registers,
    memory: CPUMemory,
}

struct State {
    cpu: CPU,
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
    IndirectIndexedY {addr: u8},
    JMPIndirect {ptr: u16},
}

#[derive(Copy, Clone, Debug)]
enum ResolvedOperand {
    None,
    Accumulator,
    Immediate {value: u8},
    Pointer {addr: u16},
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

#[derive(Copy, Clone, Debug)]
struct Instruction {
    opcode: Opcode,
    operand: Operand,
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
            + if self.z {0x2} else {0}
            + if self.i {0x4} else {0}
            + if self.d {0x8} else {0}
            + if b {0x10} else {0}
            + 0x20
            + if self.v {0x40} else {0}
            + if self.n {0x80} else {0})
    }

    fn from_byte(byte: u8) -> Flags {
        return Flags {
            c: (byte & 0x1) != 0,
            z: (byte & 0x2) != 0,
            i: (byte & 0x4) != 0,
            d: (byte & 0x8) != 0,
            v: (byte & 0x40) != 0,
            n: (byte & 0x80) != 0,
        };
    }
    
    fn update_zn(self: &mut Flags, val: u8) {
        self.z = val == 0;
        self.n = (val & 0x80) != 0;
    }
}

impl fmt::Display for Registers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "A: 0x{:0>2x}", self.a)?;
        writeln!(f, "X: 0x{:0>2x}", self.x)?;
        writeln!(f, "Y: 0x{:0>2x}", self.y)?;
        writeln!(f, "P: {}", self.p)?;
        writeln!(f, "S: 0x{:0>2x}", self.s)?;
        writeln!(f, "PC: 0x{:0>4x}", self.pc)?;
        Ok(())
    }
}

impl CPUMemory {
    fn dump(self: &CPUMemory, from: usize, to: usize) {
        if from > to {
            panic!("'from' must be less than or equal to 'to'");
        }
        if to >= self.bytes.len() {
            panic!("'to' out of bounds")
        }
        let start = from & !0xF;
        let end = (to & !0xF) + 0x10;
        for i in start..end {
            if (i & 0xF) == 0 {
                if i != start {
                    print!("\n");
                }
                print!("{i:0>4x}:");
            }
            if i >= from && i <= to {
                let byte = self.bytes[i as usize];
                print!(" {byte:0>2x}");
            } else {
                print!("   ");
            }
        }
        print!("\n");
    }

    fn bulk_write(self: &mut CPUMemory, start: usize, data: &[u8]) {
        let end = start + data.len();
        if end > self.bytes.len() {
            panic!("CPUMemory bulk write goes out of bounds");
        }
        self.bytes[start..end].copy_from_slice(data);
    }

    fn load_u8<T: Into<u16>>(self: &CPUMemory, addr: T) -> u8 {
        self.bytes[addr.into() as usize]
    }

    fn load_u16<T: Into<u16>>(self: &CPUMemory, addr: T) -> u16 {
        let u16_addr = addr.into();
        self.load_u8(u16_addr) as u16
            + ((self.load_u8(u16_addr.wrapping_add(1)) as u16) << 8)
    }

    fn store_u8<T: Into<u16>>(self: &mut CPUMemory, addr: T, val: u8) {
        self.bytes[addr.into() as usize] = val
    }

    fn store_u16<T: Into<u16>>(self: &mut CPUMemory, addr: T, val: u16) {
        let u16_addr = addr.into();
        self.store_u8(u16_addr, val as u8);
        self.store_u8(u16_addr.wrapping_add(1), (val >> 8) as u8);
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

fn decode_opcode(h: u8) -> (Opcode, Addressing) {
    match h {
        0x00 => (Opcode::BRK, Addressing::Implied),
        0x01 => (Opcode::ORA, Addressing::IndexedIndirectX),
        0x05 => (Opcode::ORA, Addressing::ZeroPage),
        0x06 => (Opcode::ASL, Addressing::ZeroPage),
        0x08 => (Opcode::PHP, Addressing::Implied),
        0x09 => (Opcode::ORA, Addressing::Immediate),
        0x0a => (Opcode::ASL, Addressing::Accumulator),
        0x0d => (Opcode::ORA, Addressing::Absolute),
        0x0e => (Opcode::ASL, Addressing::Absolute),
        0x10 => (Opcode::BPL, Addressing::Relative),
        0x11 => (Opcode::ORA, Addressing::IndirectIndexedY),
        0x15 => (Opcode::ORA, Addressing::ZeroPageX),
        0x16 => (Opcode::ASL, Addressing::ZeroPageX),
        0x18 => (Opcode::CLC, Addressing::Implied),
        0x19 => (Opcode::ORA, Addressing::AbsoluteY),
        0x1d => (Opcode::ORA, Addressing::AbsoluteX),
        0x1e => (Opcode::ASL, Addressing::AbsoluteX),
        0x20 => (Opcode::JSR, Addressing::Absolute),
        0x21 => (Opcode::AND, Addressing::IndexedIndirectX),
        0x24 => (Opcode::BIT, Addressing::ZeroPage),
        0x25 => (Opcode::AND, Addressing::ZeroPage),
        0x26 => (Opcode::ROL, Addressing::ZeroPage),
        0x28 => (Opcode::PLP, Addressing::Implied),
        0x29 => (Opcode::AND, Addressing::Immediate),
        0x2a => (Opcode::ROL, Addressing::Accumulator),
        0x2c => (Opcode::BIT, Addressing::Absolute),
        0x2d => (Opcode::AND, Addressing::Absolute),
        0x2e => (Opcode::ROL, Addressing::Absolute),
        0x30 => (Opcode::BMI, Addressing::Relative),
        0x31 => (Opcode::AND, Addressing::IndirectIndexedY),
        0x35 => (Opcode::AND, Addressing::ZeroPageX),
        0x36 => (Opcode::ROL, Addressing::ZeroPageX),
        0x38 => (Opcode::SEC, Addressing::Implied),
        0x39 => (Opcode::AND, Addressing::AbsoluteY),
        0x3d => (Opcode::AND, Addressing::AbsoluteX),
        0x3e => (Opcode::ROL, Addressing::AbsoluteX),
        0x40 => (Opcode::RTI, Addressing::Implied),
        0x41 => (Opcode::EOR, Addressing::IndexedIndirectX),
        0x45 => (Opcode::EOR, Addressing::ZeroPage),
        0x46 => (Opcode::LSR, Addressing::ZeroPage),
        0x48 => (Opcode::PHA, Addressing::Implied),
        0x49 => (Opcode::EOR, Addressing::Immediate),
        0x4a => (Opcode::LSR, Addressing::Accumulator),
        0x4c => (Opcode::JMP, Addressing::Absolute),
        0x4d => (Opcode::EOR, Addressing::Absolute),
        0x4e => (Opcode::LSR, Addressing::Absolute),
        0x50 => (Opcode::BVC, Addressing::Relative),
        0x51 => (Opcode::EOR, Addressing::IndirectIndexedY),
        0x55 => (Opcode::EOR, Addressing::ZeroPageX),
        0x56 => (Opcode::LSR, Addressing::ZeroPageX),
        0x58 => (Opcode::CLI, Addressing::Implied),
        0x59 => (Opcode::EOR, Addressing::AbsoluteY),
        0x5d => (Opcode::EOR, Addressing::AbsoluteX),
        0x5e => (Opcode::LSR, Addressing::AbsoluteX),
        0x60 => (Opcode::RTS, Addressing::Implied),
        0x61 => (Opcode::ADC, Addressing::IndexedIndirectX),
        0x65 => (Opcode::ADC, Addressing::ZeroPage),
        0x66 => (Opcode::ROR, Addressing::ZeroPage),
        0x68 => (Opcode::PLA, Addressing::Implied),
        0x69 => (Opcode::ADC, Addressing::Immediate),
        0x6a => (Opcode::ROR, Addressing::Accumulator),
        0x6c => (Opcode::JMP, Addressing::JMPIndirect),
        0x6d => (Opcode::ADC, Addressing::Absolute),
        0x6e => (Opcode::ROR, Addressing::Absolute),
        0x70 => (Opcode::BVS, Addressing::Relative),
        0x71 => (Opcode::ADC, Addressing::IndirectIndexedY),
        0x75 => (Opcode::ADC, Addressing::ZeroPageX),
        0x76 => (Opcode::ROR, Addressing::ZeroPageX),
        0x78 => (Opcode::SEI, Addressing::Implied),
        0x79 => (Opcode::ADC, Addressing::AbsoluteY),
        0x7d => (Opcode::ADC, Addressing::AbsoluteX),
        0x7e => (Opcode::ROR, Addressing::AbsoluteX),
        0x81 => (Opcode::STA, Addressing::IndexedIndirectX),
        0x84 => (Opcode::STY, Addressing::ZeroPage),
        0x85 => (Opcode::STA, Addressing::ZeroPage),
        0x86 => (Opcode::STX, Addressing::ZeroPage),
        0x88 => (Opcode::DEY, Addressing::Implied),
        0x8a => (Opcode::TXA, Addressing::Implied),
        0x8c => (Opcode::STY, Addressing::Absolute),
        0x8d => (Opcode::STA, Addressing::Absolute),
        0x8e => (Opcode::STX, Addressing::Absolute),
        0x90 => (Opcode::BCC, Addressing::Relative),
        0x91 => (Opcode::STA, Addressing::IndirectIndexedY),
        0x94 => (Opcode::STY, Addressing::ZeroPageX),
        0x95 => (Opcode::STA, Addressing::ZeroPageX),
        0x96 => (Opcode::STX, Addressing::ZeroPageY),
        0x98 => (Opcode::TYA, Addressing::Implied),
        0x99 => (Opcode::STA, Addressing::AbsoluteY),
        0x9a => (Opcode::TXS, Addressing::Implied),
        0x9d => (Opcode::STA, Addressing::AbsoluteX),
        0xa0 => (Opcode::LDY, Addressing::Immediate),
        0xa1 => (Opcode::LDA, Addressing::IndexedIndirectX),
        0xa2 => (Opcode::LDX, Addressing::Immediate),
        0xa4 => (Opcode::LDY, Addressing::ZeroPage),
        0xa5 => (Opcode::LDA, Addressing::ZeroPage),
        0xa6 => (Opcode::LDX, Addressing::ZeroPage),
        0xa8 => (Opcode::TAY, Addressing::Implied),
        0xa9 => (Opcode::LDA, Addressing::Immediate),
        0xaa => (Opcode::TAX, Addressing::Implied),
        0xac => (Opcode::LDY, Addressing::Absolute),
        0xad => (Opcode::LDA, Addressing::Absolute),
        0xae => (Opcode::LDX, Addressing::Absolute),
        0xb0 => (Opcode::BCS, Addressing::Relative),
        0xb1 => (Opcode::LDA, Addressing::IndirectIndexedY),
        0xb4 => (Opcode::LDY, Addressing::ZeroPageX),
        0xb5 => (Opcode::LDA, Addressing::ZeroPageX),
        0xb6 => (Opcode::LDX, Addressing::ZeroPageY),
        0xb8 => (Opcode::CLV, Addressing::Implied),
        0xb9 => (Opcode::LDA, Addressing::AbsoluteY),
        0xba => (Opcode::TSX, Addressing::Implied),
        0xbc => (Opcode::LDY, Addressing::AbsoluteX),
        0xbd => (Opcode::LDA, Addressing::AbsoluteX),
        0xbe => (Opcode::LDX, Addressing::AbsoluteY),
        0xc0 => (Opcode::CPY, Addressing::Immediate),
        0xc1 => (Opcode::CMP, Addressing::IndexedIndirectX),
        0xc4 => (Opcode::CPY, Addressing::ZeroPage),
        0xc5 => (Opcode::CMP, Addressing::ZeroPage),
        0xc6 => (Opcode::DEC, Addressing::ZeroPage),
        0xc8 => (Opcode::INY, Addressing::Implied),
        0xc9 => (Opcode::CMP, Addressing::Immediate),
        0xca => (Opcode::DEX, Addressing::Implied),
        0xcc => (Opcode::CPY, Addressing::Absolute),
        0xcd => (Opcode::CMP, Addressing::Absolute),
        0xce => (Opcode::DEC, Addressing::Absolute),
        0xd0 => (Opcode::BNE, Addressing::Relative),
        0xd1 => (Opcode::CMP, Addressing::IndirectIndexedY),
        0xd5 => (Opcode::CMP, Addressing::ZeroPageX),
        0xd6 => (Opcode::DEC, Addressing::ZeroPageX),
        0xd8 => (Opcode::CLD, Addressing::Implied),
        0xd9 => (Opcode::CMP, Addressing::AbsoluteY),
        0xdd => (Opcode::CMP, Addressing::AbsoluteX),
        0xde => (Opcode::DEC, Addressing::AbsoluteX),
        0xe0 => (Opcode::CPX, Addressing::Immediate),
        0xe1 => (Opcode::SBC, Addressing::IndexedIndirectX),
        0xe4 => (Opcode::CPX, Addressing::ZeroPage),
        0xe5 => (Opcode::SBC, Addressing::ZeroPage),
        0xe6 => (Opcode::INC, Addressing::ZeroPage),
        0xe8 => (Opcode::INX, Addressing::Implied),
        0xe9 => (Opcode::SBC, Addressing::Immediate),
        0xea => (Opcode::NOP, Addressing::Implied),
        0xec => (Opcode::CPX, Addressing::Absolute),
        0xed => (Opcode::SBC, Addressing::Absolute),
        0xee => (Opcode::INC, Addressing::Absolute),
        0xf0 => (Opcode::BEQ, Addressing::Relative),
        0xf1 => (Opcode::SBC, Addressing::IndirectIndexedY),
        0xf5 => (Opcode::SBC, Addressing::ZeroPageX),
        0xf6 => (Opcode::INC, Addressing::ZeroPageX),
        0xf8 => (Opcode::SED, Addressing::Implied),
        0xf9 => (Opcode::SBC, Addressing::AbsoluteY),
        0xfd => (Opcode::SBC, Addressing::AbsoluteX),
        0xfe => (Opcode::INC, Addressing::AbsoluteX),
        _ => panic!("Invalid opcode {h}")
    }
}

impl CPU {
    fn init_pc(self: &mut CPU) {
        self.registers.pc = self.memory.load_u16(0xFFFCu16);
    }

    fn decode_operand(self: &CPU, addressing: Addressing) -> Operand {
        let val_u8 = self.memory.load_u8(self.registers.pc.wrapping_add(1));
        let val_u16 = self.memory.load_u16(self.registers.pc.wrapping_add(1));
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
            Addressing::IndirectIndexedY => Operand::IndirectIndexedY {addr: val_u8},
            Addressing::JMPIndirect => Operand::JMPIndirect {ptr: val_u16},
        }
    }

    fn decode_instruction(self: &CPU) -> (Instruction, u16) {
        let opcode_num = self.memory.bytes[self.registers.pc as usize];
        let (opcode, addressing) = decode_opcode(opcode_num);
        let operand = self.decode_operand(addressing);
        let instruction_size = 1 + addressing.get_size();
        return (Instruction {opcode, operand},instruction_size);
    }

    fn resolve_operand(self: &CPU, operand: Operand) -> ResolvedOperand {
        match operand {
            Operand::None => ResolvedOperand::None,
            Operand::Accumulator => ResolvedOperand::Accumulator,
            Operand::Immediate { value } => ResolvedOperand::Immediate { value },
            Operand::Absolute { addr } => ResolvedOperand::Pointer { addr },
            Operand::AbsoluteX { base }
                => ResolvedOperand::Pointer { addr: base.wrapping_add(self.registers.x as u16) },
            Operand::AbsoluteY { base }
                => ResolvedOperand::Pointer { addr: base.wrapping_add(self.registers.y as u16) },
            Operand::ZeroPage { addr } => ResolvedOperand::Pointer { addr: addr as u16 },
            Operand::ZeroPageX { base }
                => ResolvedOperand::Pointer { addr: base.wrapping_add(self.registers.x) as u16 },
            Operand::ZeroPageY { base }
                => ResolvedOperand::Pointer { addr: base.wrapping_add(self.registers.y) as u16 },
            Operand::Relative { offset } => ResolvedOperand::Relative { offset },
            Operand::IndexedIndirectX { base } => ResolvedOperand::Pointer {
                addr: self.memory.load_u16(base.wrapping_add(self.registers.x))
            },
            Operand::IndirectIndexedY { addr } => ResolvedOperand::Pointer {
                addr: self.memory.load_u16(addr).wrapping_add(self.registers.y as u16)
            },
            Operand::JMPIndirect { ptr } => ResolvedOperand::JMPIndirect { ptr }
        }
    }

    fn load_operand(self: &CPU, operand: ResolvedOperand) -> u8 {
        match operand {
            ResolvedOperand::Accumulator => self.registers.a,
            ResolvedOperand::Immediate { value } => value,
            ResolvedOperand::Pointer { addr } => self.memory.load_u8(addr),
            _ => panic!("Cannot load from {operand:?}")
        }
    }

    fn store_to_operand(self: &mut CPU, operand: ResolvedOperand, val: u8) {
        match operand {
            ResolvedOperand::Accumulator => self.registers.a = val,
            ResolvedOperand::Pointer { addr } => self.memory.store_u8(addr, val),
            _ => panic!("Cannot save to {operand:?}")
        }
    }

    // fn load_operand(self: &CPU, operand: Operand) -> u8 {
    //     match operand {
    //         Operand::None => panic!("Cannot load from none operand"),
    //         Operand::Accumulator => self.registers.a,
    //         Operand::Immediate { value } => value,
    //         Operand::Absolute { addr } => self.memory.load_u8(addr),
    //         Operand::AbsoluteX { base }
    //             => self.memory.load_u8(base.wrapping_add(self.registers.x as u16)),
    //         Operand::AbsoluteY { base }
    //             => self.memory.load_u8(base.wrapping_add(self.registers.y as u16)),
    //         Operand::ZeroPage { addr } => self.memory.load_u8(addr),
    //         Operand::ZeroPageX { base }
    //             => self.memory.load_u8(base.wrapping_add(self.registers.x)),
    //         Operand::ZeroPageY { base }
    //             => self.memory.load_u8(base.wrapping_add(self.registers.y)),
    //         Operand::Relative { offset: _ } => panic!("Cannot load from relative operand"),
    //         Operand::IndexedIndirectX { base } => {
    //             let ptr = self.memory.load_u16(base.wrapping_add(self.registers.x));
    //             self.memory.load_u8(ptr)
    //         },
    //         Operand::IndirectIndexedY { addr } => {
    //             let base = self.memory.load_u16(addr);
    //             self.memory.load_u8(base.wrapping_add(self.registers.y as u16))
    //         },
    //         Operand::JMPIndirect { ptr: _ } => panic!("Cannot load from JMP indirect operand")
    //     }
    // }

    // fn store_to_operand(self: &mut CPU, operand: Operand, value: u8) {
    //     match operand {
    //         Operand::Accumulator => self.registers.a = value,
    //         Operand::Absolute { addr } => self.memory.store_u8(addr, value),
    //         Operand::AbsoluteX { base }
    //             => self.memory.store_u8(base.wrapping_add(self.registers.x as u16), value),
    //         Operand::AbsoluteY { base }
    //             => self.memory.store_u8(base.wrapping_add(self.registers.y as u16), value),
    //         Operand::ZeroPage { addr } => self.memory.store_u8(addr, value),
    //         Operand::ZeroPageX { base }
    //             => self.memory.store_u8(base.wrapping_add(self.registers.x), value),
    //         Operand::ZeroPageY { base }
    //             => self.memory.store_u8(base.wrapping_add(self.registers.y), value),
    //         Operand::IndexedIndirectX { base } => {
    //             let ptr = self.memory.load_u16(base.wrapping_add(self.registers.x));
    //             self.memory.store_u8(ptr, value)
    //         },
    //         Operand::IndirectIndexedY { addr } => {
    //             let base = self.memory.load_u16(addr);
    //             self.memory.store_u8(base.wrapping_add(self.registers.y as u16), value)
    //         },
    //         _ => panic!("Cannot store to operand {operand:?}")
    //     }
    // }

    fn push_u8(self: &mut CPU, val: u8) {
        self.memory.store_u8(self.registers.s as u16 + 0x100, val);
        self.registers.s = self.registers.s.wrapping_sub(1);
    }

    fn pop_u8(self: &mut CPU) -> u8 {
        self.registers.s = self.registers.s.wrapping_add(1);
        self.memory.load_u8(self.registers.s as u16 + 0x100)
    }

    fn push_u16(self: &mut CPU, val: u16) {
        self.push_u8((val >> 8) as u8);
        self.push_u8(val as u8);
    }

    fn pop_u16(self: &mut CPU) -> u16 {
        self.pop_u8() as u16 + ((self.pop_u8() as u16) << 8)
    }

    fn do_branch(self: &mut CPU, operand: ResolvedOperand) {
        self.registers.pc = self.registers.pc.wrapping_add(match operand {
            ResolvedOperand::Relative { offset } => offset,
            _ => panic!("Relative operand required for branch")
        } as i16 as u16);
    }

    fn trigger_interupt(self: &mut CPU, maskable: bool, b_bit: bool, nmi: bool) {
        if maskable && self.registers.p.i {
            return;
        }
        self.push_u16(self.registers.pc);
        self.push_u8(self.registers.p.to_byte(b_bit));
        self.registers.p.i = true;
        self.registers.pc = self.memory.load_u16(if nmi {0xFFFAu16} else {0xFFFEu16});
    }

    fn execute_instruction(self: &mut CPU, instruction: Instruction) {
        let operand = self.resolve_operand(instruction.operand);
        match instruction.opcode {
            Opcode::BRK => {
                self.registers.pc = self.registers.pc.wrapping_add(1);
                self.trigger_interupt(false, true, false);
            },
            Opcode::ORA => {
                self.registers.a |= self.load_operand(operand);
                self.registers.p.update_zn(self.registers.a);
            },
            Opcode::ASL => {
                let mut val = self.load_operand(operand);
                self.registers.p.c = (val & 0x80) != 0;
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
                    ResolvedOperand::Pointer { addr } => addr,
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
                val = (val << 1) + if old_c {1} else {0};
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
                val >>= 1;
                self.store_to_operand(operand, val);
                self.registers.p.update_zn(val);
            },
            Opcode::PHA => self.push_u8(self.registers.a),
            Opcode::JMP => {
                self.registers.pc = match operand {
                    ResolvedOperand::Pointer { addr } => addr,
                    ResolvedOperand::JMPIndirect { ptr } => {
                        let low = self.memory.load_u8(ptr);
                        let high = self.memory.load_u8(if (ptr & 0xFF) == 0xFF {
                            ptr & !0xFF
                        } else {
                            ptr + 1
                        });
                        low as u16 + ((high as u16) << 8)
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
            Opcode::RTS => self.registers.pc = self.pop_u16() + 1,
            Opcode::ADC => {
                let o1 = self.registers.a;
                let o2 = self.load_operand(operand);
                let (v1, carry1) = o1.overflowing_add(o2);
                let (v2, carry2) = v1.overflowing_add(if self.registers.p.c {1} else {0});
                self.store_to_operand(operand, v2);
                self.registers.p.c = carry1 || carry2;
                self.registers.p.v = ((v2 ^ o1) & (v2 ^ o2) & 0x80) != 0;
                self.registers.p.update_zn(v2);
            },
            Opcode::ROR => {
                let mut val = self.load_operand(operand);
                let old_c = self.registers.p.c;
                self.registers.p.c = (val & 1) != 0;
                val = (val >> 1) + if old_c {0x80} else {0};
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
                let val = self.load_operand(operand).wrapping_sub(1);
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
                // the only difference between this and addition is the bitwise NOT
                let o2 = !self.load_operand(operand);
                let (v1, carry1) = o1.overflowing_add(o2);
                let (v2, carry2) = v1.overflowing_add(if self.registers.p.c {1} else {0});
                self.store_to_operand(operand, v2);
                self.registers.p.c = carry1 || carry2;
                self.registers.p.v = ((v2 ^ o1) & (v2 ^ o2) & 0x80) != 0;
                self.registers.p.update_zn(v2);
            },
            Opcode::INC => {
                let val = self.load_operand(operand).wrapping_add(1);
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

    fn execute_next_instruction(self: &mut CPU) {
        let (instruction, instruction_size) = self.decode_instruction();
        self.registers.pc = self.registers.pc.wrapping_add(instruction_size);
        self.execute_instruction(instruction);
    }
}

fn main() {
    let mut state = State {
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
            memory: CPUMemory {
                bytes: [0; MEMORY_SIZE]
            }
        }
    };

    state.cpu.memory.bulk_write(0xFFFC, &[0x09, 0x10, 0x10, 0x00]);

    state.cpu.init_pc();
    println!("{}", state.cpu.registers);
    state.cpu.execute_next_instruction();
    println!("{}", state.cpu.registers);
}
