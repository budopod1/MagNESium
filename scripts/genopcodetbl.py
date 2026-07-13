# https://www.nesdev.org/wiki/Instruction_reference
txt = """page content omitted"""

cycle_table = {}

is_cycle_list = False
for line in txt.split("\n"):
    if line.startswith("Addressing mode 	Opcode 	Bytes 	Cycles"):
        is_cycle_list = True
    elif not line.strip():
        is_cycle_list = False
    elif is_cycle_list:
        addr_mode, opcode, byte_count, cycles, *_ = map(str.strip, line.split("\t"))
        cycle_table[opcode[1:]] = cycles

# https://www.masswerk.at/6502/6502_instruction_set.html
txt = """	‐0	‐1	‐2	‐3	‐4	‐5	‐6	‐7	‐8	‐9	‐A	‐B	‐C	‐D	‐E	‐F
0‐	BRK impl	ORA X,ind	---	---	---	ORA zpg	ASL zpg	---	PHP impl	ORA #	ASL A	---	---	ORA abs	ASL abs	---
1‐	BPL rel	ORA ind,Y	---	---	---	ORA zpg,X	ASL zpg,X	---	CLC impl	ORA abs,Y	---	---	---	ORA abs,X	ASL abs,X	---
2‐	JSR abs	AND X,ind	---	---	BIT zpg	AND zpg	ROL zpg	---	PLP impl	AND #	ROL A	---	BIT abs	AND abs	ROL abs	---
3‐	BMI rel	AND ind,Y	---	---	---	AND zpg,X	ROL zpg,X	---	SEC impl	AND abs,Y	---	---	---	AND abs,X	ROL abs,X	---
4‐	RTI impl	EOR X,ind	---	---	---	EOR zpg	LSR zpg	---	PHA impl	EOR #	LSR A	---	JMP abs	EOR abs	LSR abs	---
5‐	BVC rel	EOR ind,Y	---	---	---	EOR zpg,X	LSR zpg,X	---	CLI impl	EOR abs,Y	---	---	---	EOR abs,X	LSR abs,X	---
6‐	RTS impl	ADC X,ind	---	---	---	ADC zpg	ROR zpg	---	PLA impl	ADC #	ROR A	---	JMP ind	ADC abs	ROR abs	---
7‐	BVS rel	ADC ind,Y	---	---	---	ADC zpg,X	ROR zpg,X	---	SEI impl	ADC abs,Y	---	---	---	ADC abs,X	ROR abs,X	---
8‐	---	STA X,ind	---	---	STY zpg	STA zpg	STX zpg	---	DEY impl	---	TXA impl	---	STY abs	STA abs	STX abs	---
9‐	BCC rel	STA ind,Y	---	---	STY zpg,X	STA zpg,X	STX zpg,Y	---	TYA impl	STA abs,Y	TXS impl	---	---	STA abs,X	---	---
A‐	LDY #	LDA X,ind	LDX #	---	LDY zpg	LDA zpg	LDX zpg	---	TAY impl	LDA #	TAX impl	---	LDY abs	LDA abs	LDX abs	---
B‐	BCS rel	LDA ind,Y	---	---	LDY zpg,X	LDA zpg,X	LDX zpg,Y	---	CLV impl	LDA abs,Y	TSX impl	---	LDY abs,X	LDA abs,X	LDX abs,Y	---
C‐	CPY #	CMP X,ind	---	---	CPY zpg	CMP zpg	DEC zpg	---	INY impl	CMP #	DEX impl	---	CPY abs	CMP abs	DEC abs	---
D‐	BNE rel	CMP ind,Y	---	---	---	CMP zpg,X	DEC zpg,X	---	CLD impl	CMP abs,Y	---	---	---	CMP abs,X	DEC abs,X	---
E‐	CPX #	SBC X,ind	---	---	CPX zpg	SBC zpg	INC zpg	---	INX impl	SBC #	NOP impl	---	CPX abs	SBC abs	INC abs	---
F‐	BEQ rel	SBC ind,Y	---	---	---	SBC zpg,X	INC zpg,X	---	SED impl	SBC abs,Y	---	---	---	SBC abs,X	INC abs,X	---"""

lines = txt.split("\n")
i = -1
for line in lines[1:]:
    parts = line.split("\t")
    for part in parts[1:]:
        i += 1
        if part == "---":
            continue
        name, _, addr = part.partition(" ")
        # 0x09 => (Opcode::ORA, Addressing::Immediate),
        addr_name = {
            "impl": "Implied",
            "X,ind": "IndexedIndirectX",
            "zpg": "ZeroPage",
            "#": "Immediate",
            "A": "Accumulator",
            "abs": "Absolute",
            "rel": "Relative",
            "ind,Y": "IndirectIndexedY",
            "zpg,X": "ZeroPageX",
            "abs,Y": "AbsoluteY",
            "abs,X": "AbsoluteX",
            "ind": "JMPIndirect",
            "zpg,Y": "ZeroPageY"
        }[addr]
        i_hex = f"{i:02X}"
        cycles = cycle_table[i_hex]
        cross_penalty = "false"
        if "if branch taken" in cycles:
            cycles = cycles.split(" ")[0]
        elif "if page crossed" in cycles:
            cycles = cycles.split(" ")[0]
            cross_penalty = "true"
        print(f"0x{i_hex} => Opinfo::new(Opcode::{name}, Addressing::{addr_name}, {cycles}),")
