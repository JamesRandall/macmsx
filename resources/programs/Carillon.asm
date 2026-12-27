; CARILLON: eight bells, ringing Plain Bob Major on Konami's sound chip.
;
; English church bells don't play tunes. They ring every order they can, by
; rule: from one row to the next a bell may only swap with a neighbour. Here
; the computer works out each row as it goes, as ringers have since the 1650s,
; and 112 rows on they're back where they began.
;
; It's for any MSX. The cartridge has an SCC on it for the bells, which have
; all five of its voices to die away in, and the MSX's own chip plays along.
;
; Up and down: how fast. Space: rest a while.

        .mapper konamiscc

VRAM_NAMES   equ $1800
VRAM_COLOURS equ $2000
RED          equ 128        ; the treble's numbers, 1 to 8, and
BLUE         equ 136        ; the eighth's
BELLS        equ 144        ; three pictures of a bell, nine tiles each

enum $C000
SEED     dw
ROW      ds 8               ; who's ringing in which place
PLACE    db                 ; whose turn it is
CHANGE   db                 ; how far through this lead, of 16
LEADS    db
COUNT    dw                 ; how many rows so far
BLOWS    db                 ; frames until the next
PACE     db                 ; and from each to the one after
RESTING  db
WAS      db                 ; what was held last frame
SWING    ds 8               ; how long since each was pulled
NEXT     db                 ; which of the chip's voices is next
LEVEL    ds 5               ; how loud each is
LINES    ds 32*11           ; the rows so far, as they're shown
MUSIC    ds 8+6*16
ende

        include "lib/start.asm"

main:   xor a
        ld (CLIKSW),a
        inc a
        ld (BDRCLR),a
        ld (BAKCLR),a
        ld a,15
        ld (FORCLR),a
        call INIGRP
        call DISSCR
        call draw
        call ENASCR
        ld a,$3F            ; the chip's where this bank of the cartridge would be
        ld ($9000),a
        ld hl,bell
        ld de,$9800
        ld b,4
.wave   push bc
        push hl
        ld bc,32
        ldir
        pop hl
        pop bc
        djnz .wave
        ld a,31
        ld ($988F),a
        ld hl,tune
        xor a
        call music_start
        ld a,11
        ld (PACE),a
        call begin_again
loop:   call frame
        call hands
        call fade
        ld a,(RESTING)
        or a
        jr nz,loop
        call music_play
        call swing
        ld hl,BLOWS
        dec (hl)
        jr nz,loop
        ld a,(PACE)
        ld (hl),a
        call blow
        jr loop

; One bell.
blow:   ld a,(PLACE)
        ld e,a
        ld d,0
        ld hl,ROW
        add hl,de
        ld a,(hl)
        push af
        ld e,a              ; pull it
        ld hl,SWING
        add hl,de
        ld (hl),16
        add a,a             ; and sound it
        ld e,a
        ld hl,scale
        add hl,de
        ld a,(hl)
        inc hl
        ld d,(hl)
        ld e,a
        ld a,(NEXT)
        inc a
        cp 5
        jr c,.voice
        xor a
.voice  ld (NEXT),a
        ld c,a
        ld b,0
        ld hl,$9880
        add hl,bc
        add hl,bc
        ld (hl),e
        inc hl
        ld (hl),d
        ld hl,LEVEL
        add hl,bc
        ld (hl),15*6
        pop af
        call show
        ld hl,PLACE
        inc (hl)
        ld a,(hl)
        cp 8
        ret c
        ld (hl),0
        call scroll
        ld hl,(COUNT)
        inc hl
        ld (COUNT),hl
        bit 0,l             ; after each two rows, there's a breath
        jr nz,.on
        ld a,(PACE)
        ld hl,BLOWS
        add a,(hl)
        ld (hl),a
.on     call count
; The next row: every pair swaps, or all but the first and last; and at the
; end of a lead, when the treble's back in front, all but the first two.
next:   ld hl,(COUNT)       ; (two rows to begin with that aren't changed)
        ld de,2
        or a
        sbc hl,de
        ret c
        ld hl,CHANGE
        ld a,(hl)
        inc (hl)
        bit 0,a
        ld hl,ROW
        ld b,4
        jr z,.swap
        inc hl
        ld b,3
        cp 15
        jr nz,.swap
        inc hl
        xor a
        ld (CHANGE),a
        ld de,LEADS
        ld a,(de)
        inc a
        ld (de),a
        cp 7
        jr nz,.swap
        push hl
        push bc
        ld hl,-1            ; that's all 112
        ld (COUNT),hl
        xor a
        ld (LEADS),a
        pop bc
        pop hl
.swap   ld a,(hl)
        inc hl
        ld c,(hl)
        ld (hl),a
        dec hl
        ld (hl),c
        inc hl
        inc hl
        djnz .swap
        ret

begin_again:
        ld hl,ROW
        ld b,8
        xor a
.bell   ld (hl),a
        inc hl
        inc a
        djnz .bell
        ld a,30
        ld (BLOWS),a
        ret

; Every bell gets quieter: quickly to start with, then slowly.
fade:   ld hl,LEVEL
        ld de,$988A
        ld b,5
.voice  ld a,(hl)
        or a
        jr z,.done
        dec (hl)
        cp 60
        jr c,.slow
        dec (hl)
.slow   ld c,-1             ; (there are six of these to each of the chip's)
        ld a,(hl)
.six    inc c
        sub 6
        jr nc,.six
        ld a,c
.done   ld (de),a
        inc hl
        inc de
        djnz .voice
        ret

; Up and down for how fast, space to stop and start.
hands:  xor a
        call GTTRIG
        ld b,a
        xor a
        push bc
        call GTSTCK
        pop bc
        ld c,a
        ld a,b
        and $80
        or c
        ld hl,WAS
        cp (hl)
        ret z
        ld (hl),a
        ld hl,PACE
        cp $80
        jr z,.rest
        cp 1
        jr z,.faster
        cp 5
        ret nz
        ld a,(hl)
        cp 24
        ret nc
        inc (hl)
        ret
.faster ld a,(hl)
        cp 6
        ret c
        dec (hl)
        ret
.rest   ld hl,RESTING
        ld a,(hl)
        xor 1
        ld (hl),a
        jp music_quiet

; Swings each bell that was pulled: one way, the other, and back.
swing:  ld hl,SWING
        ld b,8
.bell   ld a,(hl)
        or a
        jr z,.next
        dec (hl)
        ld c,1
        cp 16
        jr z,.pose
        ld c,2
        cp 8
        jr z,.pose
        ld c,0
        cp 1
        jr z,.pose
.next   inc hl
        djnz .bell
        ret
.pose   push hl
        push bc
        ld a,8
        sub b
        call pose
        pop bc
        pop hl
        jr .next

; Shows bell A as in picture C.
pose:   add a,a
        add a,a
        ld l,a
        ld h,0
        ld de,VRAM_NAMES+32*5
        add hl,de
        ld a,c              ; nine tiles to each
        add a,a
        add a,a
        add a,a
        add a,c
        add a,BELLS
        ld b,3
.down   push bc
        push hl
        ld b,3
.across call WRTVRM
        inc a
        inc hl
        djnz .across
        pop hl
        ld de,32
        add hl,de
        pop bc
        djnz .down
        ret

; Adds bell A to the row that's being rung, at the bottom.
show:   ld c,a
        ld b,"1"
        or a
        jr nz,.not
        ld b,RED
.not    cp 7
        jr nz,.other
        ld b,BLUE
.other  add a,b
        push af
        ld a,(PLACE)
        add a,a
        ld e,a
        ld d,0
        ld hl,LINES+32*10+8
        add hl,de
        pop af
        ld (hl),a
        ld hl,VRAM_NAMES+32*22+8
        add hl,de
        jp WRTVRM

; Moves all the rows up one.
scroll: ld hl,LINES+32
        ld de,LINES
        ld bc,32*10
        ldir
        ld hl,LINES+32*10+8
        ld b,16
.wipe   ld (hl),32
        inc hl
        djnz .wipe
        ld hl,LINES
        ld de,VRAM_NAMES+32*12
        ld bc,32*11
        jp LDIRVM

; How many rows there have been, of 112, at the bottom left.
count:  ld hl,(COUNT)
        ld de,-2
        add hl,de
        jr c,.some
        ld hl,0
.some   ld a,l
        ld hl,VRAM_NAMES+32*22+2
        ld b,100
        call .digit
        ld b,10
        call .digit
        add a,"0"
        jp WRTVRM
.digit  ld c,"0"-1
.more   inc c
        sub b
        jr nc,.more
        add a,b
        push af
        ld a,c
        call WRTVRM
        inc hl
        pop af
        ret

; The screen.
draw:   ld hl,0
        call letters
        ld hl,VRAM_COLOURS  ; white on black, or on a very dark blue under them
        ld bc,$800
        ld a,$F1
        call fill_thirds
        ld hl,VRAM_COLOURS+$800+32*8
        ld bc,$F00
        ld a,$E1
        call FILVRM
        ld hl,($0004)       ; more numbers, in red and blue
        ld de,"1"*8
        add hl,de
        push hl
        ld de,RED*8
        ld bc,64
        call thirds
        pop hl
        ld de,BLUE*8
        ld bc,64
        call thirds
        ld hl,VRAM_COLOURS+RED*8
        ld bc,64
        ld a,$91
        call fill_thirds
        ld hl,VRAM_COLOURS+BLUE*8
        ld bc,64
        ld a,$71
        call fill_thirds
        ld hl,VRAM_COLOURS+BELLS*8
        ld bc,72
        ld a,$A1
        call fill_thirds
        ld hl,VRAM_COLOURS+BELLS*8+72
        ld bc,144
        ld a,$B1
        call fill_thirds
        ld hl,pictures      ; the bells are drawn whole, and have to be cut into tiles
        ld ix,BELLS*8
        ld b,3
.bell   push bc
        ld b,3
.down   push bc
        ld b,3
.across push bc
        push hl
        ld b,8
.row    ld a,(hl)
        inc hl
        inc hl
        inc hl
        push hl
        push ix
        pop hl
        call WRTVRM
        ld de,$800
        add hl,de
        call WRTVRM
        inc ix
        pop hl
        djnz .row
        pop hl
        inc hl
        pop bc
        djnz .across
        ld de,24-3
        add hl,de
        pop bc
        djnz .down
        pop bc
        djnz .bell
        ld hl,VRAM_NAMES
        ld bc,768
        ld a,32
        call FILVRM
        ld hl,LINES
        ld de,LINES+1
        ld bc,32*11-1
        ld (hl),32
        ldir
        ld hl,title
        ld de,VRAM_NAMES+32+5
        call print
        ld hl,sub_title
        ld de,VRAM_NAMES+32*2+7
        call print
        ld hl,help
        ld de,VRAM_NAMES+32*23+1
        call print
        xor a
.each   push af
        ld c,0
        call pose
        pop af
        push af
        add a,a
        add a,a
        ld e,a
        ld d,0
        ld hl,VRAM_NAMES+32*8+1
        add hl,de
        pop af
        push af
        ld b,"1"
        or a
        jr nz,.not
        ld b,RED
.not    cp 7
        jr nz,.white
        ld b,BLUE
.white  add a,b
        call WRTVRM
        pop af
        inc a
        cp 8
        jr nz,.each
        ret

title:     db "C  A  R  I  L  L  O  N",0
sub_title: db "Plain Bob Major, on 8",0
help:      db "Up, down: speed    Space: rest",0

; The bells, from the treble down: C6 to C5. (The chip wants one less than a PSG would.)
scale:  dw 106,112,126,142,159,169,190,213

; Something like a bell's sound: its hum, the note, the third, the fifth and the octave over it.
bell:   db 0,62,98,100,77,50,36,37,42,37,18,-8,-28,-32,-22,-8
        db 0,8,22,32,28,8,-18,-37,-42,-37,-36,-50,-77,-100,-98,-62

pictures:
        .dots "..........####.........."
        .dots ".........##..##........."
        .dots "..........####.........."
        .dots ".........######........."
        .dots "........########........"
        .dots ".......####.#####......."
        .dots ".......###.######......."
        .dots ".......##.#######......."
        .dots "......###.########......"
        .dots "......###.########......"
        .dots "......###.########......"
        .dots "......###.########......"
        .dots "......###.########......"
        .dots ".....####.#########....."
        .dots ".....####.#########....."
        .dots ".....###.##########....."
        .dots "....####.###########...."
        .dots "...#####.############..."
        .dots "..#######.############.."
        .dots "..####################.."
        .dots "........................"
        .dots "..........####.........."
        .dots "...........##..........."
        .dots "........................"

        .dots "...............####....."
        .dots "..............##..##...."
        .dots "..............#####....."
        .dots "............#######....."
        .dots "..........##########...."
        .dots ".........###.########..."
        .dots "........###.#########..."
        .dots ".......###.##########..."
        .dots "......###.############.."
        .dots ".....###.#############.."
        .dots "....###.##############.."
        .dots "....##.###############.."
        .dots "...###.##############..."
        .dots "..###.###############..."
        .dots ".####.##############...."
        .dots "####################...."
        .dots "..#################....."
        .dots "....###############....."
        .dots "..#...############......"
        .dots ".###.....#########......"
        .dots ".####.......#####......."
        .dots "..##..........###......."
        .dots "........................"
        .dots "........................"

        .dots ".....####..............."
        .dots "....##..##.............."
        .dots ".....#####.............."
        .dots ".....#######............"
        .dots "....##########.........."
        .dots "...###.########........."
        .dots "...##.##########........"
        .dots "...##.###########......."
        .dots "..###.############......"
        .dots "..###.#############....."
        .dots "..###.##############...."
        .dots "..###.##############...."
        .dots "...##.###############..."
        .dots "...###.###############.."
        .dots "....##.################."
        .dots "....####################"
        .dots ".....#################.."
        .dots ".....###############...."
        .dots "......############...#.."
        .dots "......#########.....###."
        .dots ".......#####.......####."
        .dots ".......###..........##.."
        .dots "........................"
        .dots "........................"

; What the MSX's own chip plays underneath: slow chords that go with any order of C major.
tune:   db 10
        dw .low,.middle,.high,0
.low    db voice+0,long+32,nC2,nF2,nA2,nG2,nC2,nD2,nG2,nC2,again
        dw .low
.middle db voice+1,long+4
        db play : dw .c
        db play : dw .f
        db play : dw .a
        db play : dw .g
        db play : dw .c
        db play : dw .d
        db play : dw .g
        db play : dw .c
        db again : dw .middle
.c      db nC4,nE4,nG4,nE4,nC4,nE4,nG4,nE4,back
.f      db nC4,nF4,nA4,nF4,nC4,nF4,nA4,nF4,back
.a      db nC4,nE4,nA4,nE4,nC4,nE4,nA4,nE4,back
.g      db nB3,nD4,nG4,nD4,nB3,nD4,nG4,nD4,back
.d      db nD4,nF4,nA4,nF4,nD4,nF4,nA4,nF4,back
.high   db voice+2,long+32,rest,rest,nE4,nD4,nE4,nF4,nD4,nE4
        db again : dw .high

;          wave, FM, loud, fade, to, vibrato
voices: db 0,0,9,12,5,0
        db 0,0,6,7,2,0
        db 0,0,5,20,3,1
waves:

        include "lib/music.asm"
