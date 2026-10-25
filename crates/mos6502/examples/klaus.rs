use mos6502::{Cpu, Memory};

fn main() {
    let path = std::env::args().nth(1).expect("path to test binary");
    let data = std::fs::read(path).expect("read test binary");
    let mut memory = Memory::new();
    memory.load(0, &data);

    let mut cpu = Cpu::new();
    cpu.pc = 0x0400;
    let mut previous_pc = cpu.pc;
    let mut steps = 0u64;

    loop {
        cpu.step(&mut memory);
        steps += 1;
        if cpu.pc == previous_pc {
            println!(
                "trap at ${:04X} after {steps} instructions ({} cycles)",
                cpu.pc, cpu.cycles
            );
            return;
        }
        previous_pc = cpu.pc;
        if steps > 200_000_000 {
            println!("no trap after {steps} instructions, pc=${:04X}", cpu.pc);
            return;
        }
    }
}
