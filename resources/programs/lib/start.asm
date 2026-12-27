; What every cartridge here begins with, and does to get going.
;
; The program goes on to say where it starts, with `main`. It has $C000 to
; $CFFF to itself, cleared.

        org $4000
        db "AB"
        dw begin,0,0,0,0,0,0

begin:  ld sp,(HIMEM)
        ld hl,$C000         ; memory starts with anything in it
        ld de,$C001
        ld bc,$FFF
        ld (hl),0
        ldir
        call whole
        jp main

; The BIOS has only switched in the cartridge from $4000: this has the half
; from $8000 come from the same place, however deep in slots that is.
whole:  call RSLREG
        rrca
        rrca
        and 3
        ld c,a
        ld b,0
        ld hl,EXPTBL
        add hl,bc
        ld a,(hl)
        and $80
        or c
        ld c,a
        jp p,.simple
        inc hl              ; (a slot with slots in keeps which is which at SLTTBL)
        inc hl
        inc hl
        inc hl
        ld a,(hl)
        and %1100
        or c
        ld c,a
.simple ld a,c
        ld h,$80
        jp ENASLT

; Copies the letters the MSX has built in to HL in video memory, and to the
; other two thirds of the screen too.
letters:
        ld de,32*8
        add hl,de
        ld b,3
.third  push bc
        push hl
        ex de,hl
        ld hl,($0004)
        ld bc,32*8
        add hl,bc
        ld bc,96*8
        call LDIRVM
        pop hl
        ld de,$800
        add hl,de
        pop bc
        djnz .third
        ret

; Copies BC bytes from HL to DE in video memory, and to the other two thirds.
thirds: ld a,3
.third  push af
        push hl
        push de
        push bc
        call LDIRVM
        pop bc
        pop hl
        ld de,$800
        add hl,de
        ex de,hl
        pop hl
        pop af
        dec a
        jr nz,.third
        ret
; Fills BC bytes from HL in video memory with A, and in the other two thirds.
fill_thirds:
        ld d,3
.third  push af
        push bc
        push de
        push hl
        call FILVRM
        pop hl
        ld de,$800
        add hl,de
        pop de
        pop bc
        pop af
        dec d
        jr nz,.third
        ret

; Puts the text at HL, up to a 0, at DE in video memory.
print:  ld a,(hl)
        inc hl
        or a
        ret z
        ex de,hl
        call WRTVRM
        inc hl
        ex de,hl
        jr print

; Waits for the next frame.
frame:  ld hl,JIFFY
        ld a,(hl)
.wait   cp (hl)
        jr z,.wait
        ret

; A number nobody could guess, or hardly anybody.
random: ld hl,(SEED)
        ld a,h
        rra
        ld a,l
        rra
        xor h
        ld h,a
        ld a,l
        rra
        ld a,h
        rra
        xor l
        ld l,a
        xor h
        ld h,a
        ld (SEED),hl
        ret
