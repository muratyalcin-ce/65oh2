# 65oh2 

A Mostek 6502 microprocessor emulator written in Rust, with [GPUI](https://gpui.rs/) for the studio. It includes:

- a cycle-aware 6502 CPU core
- a two-pass assembler
- a source editor with syntax highlighting
- breakpoints and trace points
- CPU, stack, memory, display and console views
- a machine-code listing
- resizable panels
- JSON / CSV / custom-separated trace export


## Quick start

```bash
cargo run -p studio
```

Auto-run the built-in demo:

```bash
cargo run -p studio -- --run
```

The binary is also available at `target/debug/6502-studio`.

### Linux dependencies

GPUI needs a working graphics stack plus the usual development headers. On Arch-based systems:

```bash
sudo pacman -S base-devel pkgconf libxkbcommon wayland fontconfig \
    freetype2 vulkan-icd-loader libx11
```

Debian/Ubuntu package names are similar (`build-essential`, `pkg-config`,
`libxkbcommon-dev`, `libwayland-dev`, `libfontconfig1-dev`,
`libfreetype6-dev`, `libvulkan-dev`, `libx11-dev`).

The workspace pins `libc = "=0.2.180"` because GPUI 0.2.2 pulls in an older
`xattr` crate that still expects `libc::ENOATTR` on Linux.

## Project layout

```text
crates/
  mos6502/        CPU, memory bus, official opcode table, disassembler
  mos6502-asm/    two-pass assembler and expression parser
  machine/        system bus, console, keyboard and 64x32 display
  studio/         GPUI workbench
```

## Using the workbench

### Editor

| Keyboard Shortcut | Function                                |
| `Ctrl+B`          | assemble                                |
| `F5`              | run / pause                             |
| `F10`             | step one instruction                    |
| `Ctrl+Shift+R`    | reset the machine                       |
| `F9`              | toggle a breakpoint at the cursor line  |
| `Shift+F9`        | toggle a trace point at the cursor line |

Click the line number column to toggle a breakpoint. Right-click a source line to toggle a
trace point. 

### Debugger views

| View | Description |
| **CPU** | registers, flags, cycle count and next instruction |
| **STACK** | one byte per row, scrollable, follows `SP` unless manually scrolled|
| **MEMORY** | hex/ASCII view, scrollable, follows `PC` unless manually scrolled|
| **MACHINE CODE** | address, emitted bytes and source line for assembled code|
| **DISPLAY** | 64x32 monochrome framebuffer|
| **CONSOLE** | text output and injected key buttons|

Panel edges are draggable. Double-click a divider to restore that split's default.

### Trace export

`TRACE SETTINGS` opens a floating settings window. `RUN TRACE` is a separate
action that records and exports using the current settings.

Trace points select which source lines are recorded. Enable **All executed
instructions** to record everything.

The trace runner:

- reassembles the current source locally
- runs a cloned machine from the program entry point
- records state for each selected instruction
- stops at `BRK`, 1,000,000 instructions, or 100,000 records
- never changes the visible machine state

The trace runner supports 3 output formats: JSON, TXT (with the ability to select a seperator) and CSV.

Available fields:

```text
LINE  PC  BYTES  SOURCE  A  X  Y  SP  P  FLAGS  CYCLES  INST CYCLES
```

Columns are exported in the order selected in **TRACE SETTINGS**. Use the
`UP`/`DN` buttons beside selected fields to change their column order. CSV and
TEXT use the labels shown above as headers, JSON uses lowercase keys such as
`address` and `instruction_cycles`.

`PC` is exported as a 16-bit address (for example `0600`). `SP` is exported as
the full 16-bit stack address, `01xx` (for example `01FD`), rather than only the
8-bit stack-pointer value.

### State timing

`TRACE SETTINGS` has a **STATE TIMING** choice:

- **BEFORE** _(default)_: `PC`, registers, flags, `SP` and cycles are the state
  entering the instruction.
- **AFTER**:`PC`, registers, flags, `SP` and cycles are the state after the
  instruction executes. For a taken branch or jump, `PC` is the target address.

In both modes, `BYTES` and `SOURCE` identify the instruction that was executed.
`INSTRUCTION CYCLES` is always the cost of that instruction.

## Assembly syntax

Comments start with `;`. A line whose first non-space character is `*` is also
treated as a comment.

```asm
; comment
start:                  ; label
        lda #$42        ; instruction
```

Mnemonics and directive names are case-insensitive. Labels and constants are
case-sensitive.

### Numbers and expressions

Supported number formats:

```asm
$FF         ; hexadecimal
0xFF        ; hexadecimal
%1010       ; binary
0b1010      ; binary
42          ; decimal
'A'         ; character literal
```

Expressions support labels, constants, `.` (current location counter),
parentheses, and:

```text
+  -  *  /  &  |  ^  <<  >>
<expr   low byte
>expr   high byte
~expr   bitwise complement
```

Branch targets are range-checked by the assembler.

## Directives

All directives are written with a leading dot. The assembler currently supports:

| Directive | Aliases | Purpose |
|---|---|---|
| `.org <address>` | | Set the output location counter |
| `.align <boundary>` | | Advance to the next boundary |
| `.byte <values...>` | `.db` | Emit bytes, character literals and strings |
| `.word <values...>` | `.dw` | Emit little-endian 16-bit words |
| `.ascii "<strings...>"` | | Emit raw string bytes |
| `.asciiz "<strings...>"` | `.text` | Emit strings followed by a zero byte |
| `.fill <count>[, <value>]` | | Emit `count` copies of a byte (default `$00`) |
| `.equ <name>, <expr>` | `name = <expr>` | Define a constant |
| `.entry <expr>` | `.run` | Set the program entry point |

### `.org` - place output at a fixed address

`.org` sets where subsequent bytes are emitted. This is the standard way to put
data at a specific address:

```asm
        .org $1000
table:
        .byte $01, $02, $03, $04
```

Multiple `.org` blocks are allowed:

```asm
        .org $0600
start:
        lda table
        brk

        .org $1000
table:
        .byte $10, $20, $30
```

The GUI loads all emitted segments into the 64 KiB machine. `.org` values must
fit in `$0000-$FFFF` and must be resolvable during the first assembly pass.

### `.align` - align data

```asm
        .org $0600
        .align 16
buffer:
        .fill 16
```

The boundary must be a positive known value.

### `.byte` / `.db` - byte data

```asm
        .byte $00, $FF, %1010, 'A'
        .byte "hello"
        .byte $01, "AB", 0
```

Strings emit their UTF-8 bytes directly, without a terminator.

### `.word` / `.dw` - 16-bit data

Words are emitted little-endian, as the 6502 expects:

```asm
        .word $1234
        .word start, table, $FFFF
```

This emits `$34 $12` for `$1234`.

### `.ascii` - raw strings

```asm
message:
        .ascii "HELLO"
```

No terminator is added.

### `.asciiz` / `.text` - zero-terminated strings

```asm
message:
        .asciiz "HELLO"
```

`message` contains `HELLO` followed by `$00`.

Multiple strings can be listed:

```asm
        .asciiz "Hello, ", "world!"
```

### `.fill` - repeated bytes

```asm
        .fill 16, $EA    ; 16 NOP bytes
        .fill 4          ; 4 zero bytes
```

The count must be known during the first pass.

### `.equ` - constants

```asm
SCREEN = $F100
BORDER = $D020

        .equ COUNT, 10
        lda #COUNT
```

Use either `name = expression` or `.equ name, expression`.

### `.entry` / `.run` - execution start

```asm
        .entry start

start:
        ...
```

Without `.entry`, the assembler uses a symbol named `start`, then `main`, then
the first emitted address.

# `.org` - placing data at a fixed address

```asm
        .org $1000
sprite:
        .byte $00, $01, $02, $03
```

## Memory map

The machine exposes a flat 64 KiB address space:

| Address | Device |
|---|---|
| `$0000-$00FF` | Zero page RAM |
| `$0100-$01FF` | Hardware stack |
| `$0200-$EFFF` | General RAM |
| `$F000` | Console data (write a byte to print) |
| `$F001` | Console status (bit 0 = key available) |
| `$F002` | Keyboard data (read clears the latched key) |
| `$F100-$F8FF` | 64x32 monochrome display, one byte per pixel |
| `$FFFA-$FFFF` | 6502 vectors |
| other | RAM |

## Example

```asm
; Print a message and fill the display.

        .org $0600

start:
        lda #$00
        sta $10
        lda #$F1
        sta $11

        ldx #$08
page:
        ldy #$00
fill:
        tya
        and #$03
        sta ($10),y
        iny
        bne fill
        inc $11
        dex
        bne page

        ldx #$00
print:
        lda message,x
        beq done
        sta $F000
        inx
        bne print

done:
        brk

message:
        .asciiz "Hello, 6502!"
```

The built-in editor starts with this program.

## CPU support

The core implements all official 6502 opcodes, including:

- all addressing modes
- binary and decimal ADC/SBC
- page-crossing and branch cycle penalties
- the indirect JMP page-wrap bug
- stack operations, interrupts, reset, BRK, JSR/RTS and RTI

Unofficial opcodes currently behave as two-cycle no-ops. BRK halts the GUI run
loop.

## Testing

```bash
cargo test --workspace
cargo clippy --workspace --all-targets
```

The CPU can be checked against Klaus Dormann's 6502 functional test:

```bash
curl -L -o /tmp/6502_functional_test.bin \
  https://raw.githubusercontent.com/Klaus2m5/6502_65C02_functional_tests/master/bin_files/6502_functional_test.bin

cargo run --release -p mos6502 --example klaus -- /tmp/6502_functional_test.bin
```

The expected success trap is `$3469`.

## Known limitations

- Source files are not loaded or saved to disk yet (will be added).
- Breakpoints and trace points are line-based. Inserting or deleting lines above
  them does not renumber them (will be fixed).
- Trace runs from entry and ignores the current paused state.
- Trace runs are synchronous after path selection and are capped at 1,000,000
  instructions / 100,000 records.
- Only official opcodes are implemented.
- There is no linker, segment system, `.include`, `.incbin`, or macro support yet.
- There is no `.data <address>` directive, use `.org`.
- Trace export currently includes CPU/source/instruction fields, not memory or
  stack snapshots.

## Font
The UI bundles **VT323** by Peter Hull, licensed under the SIL Open Font License (see [crates/studio/assets/fonts/OFL.txt](crates/studio/assets/fonts/OFL.txt)).

## License
MIT. See [LICENSE](LICENSE)
