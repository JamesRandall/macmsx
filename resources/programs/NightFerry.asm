; NIGHT FERRY: a small ship crosses a bay, by dusk, night, dawn and day.
;
; For an MSX2 or anything after it. The V9938 does nearly all the work:
;   - its command engine draws the hills, and moves the ship
;   - an interrupt every eight lines changes one colour of its palette, so
;     there's a whole sky in what's really a single one
;   - below the waterline each line's nudged sideways by the register that's
;     meant for centring the picture on a television, which makes it ripple
; With MSX-MUSIC there's a band, and without it the three voices of the PSG.
;
; Space: on to the next part of the day.

BLACK   equ 0               ; the sixteen colours
SKY     equ 1
STARS   equ 2
FAR     equ 3
NEAR    equ 4
MOON    equ 5
HULL    equ 6
WHITE   equ 7
WINDOWS equ 8
FUNNEL  equ 9
LAMP    equ 10
LETTERS equ 11

SHORE   equ 120             ; the first line that's water
BANDS   equ SHORE/8
SHIP_Y  equ SHORE-18
; The second page, which isn't shown: the bay without the ship, the ship and
; its reflection, and somewhere to put them together.
CLEAN   equ 256
SHIPS   equ 256+40
BENCH   equ 256+80

enum $C000
RIPPLE  ds 768              ; three sizes of wave, four times over
CMD     ds 15               ; a command, on its way
DOWN    dw                  ; where the next row of its reflection goes
SEED    dw
BAND    db                  ; which the picture's got to
NOW     ds 17*3             ; the sky and hills, as red, green and blue
SHOWN   ds BANDS*4          ; and as the palette wants them: sky and stars
UNDER   ds BANDS*2          ;   the sky in the water
HILLS   ds 4                ;   the hills
HILLS2  ds 4                ;   and in the water
SCENE   db
PASSING db                  ; how long until the next
DRIFT   db                  ; of the ripples
SHIP    db                  ; how far across it is
HEADING db
TURN    db                  ; waiting at a jetty
TICKS   db
WAS     db
MUSIC   ds 8+6*16
ende

        include "lib/start.asm"

main:   xor a
        ld (CLIKSW),a
        ld a,(MSXVER)
        or a
        jr nz,.new
        call INITXT
        ld hl,sorry
.say    ld a,(hl)
        inc hl
        or a
        jr z,$
        call CHPUT
        jr .say
.new    di
        ld hl,settings      ; SCREEN 5, 212 lines, no sprites
        ld bc,11*256+$99
        ld d,$80
.set    ld a,(hl)
        inc hl
        out (c),a
        out (c),d
        inc d
        djnz .set
        ld a,(RG9SAV)       ; (fifty frames a second, if that's what there are)
        and 2
        or $80
        ld d,a
        ld e,9
        call register
        ei
        ld hl,(JIFFY)
        set 0,l
        ld (SEED),hl
        ld b,3
        ld hl,ripples       ; (each is a quarter of the page it'll have)
        ld de,RIPPLE
.wave   push bc
        ld b,4
.part   push bc
        push hl
        ld bc,64
        ldir
        pop hl
        pop bc
        djnz .part
        ld bc,64
        add hl,bc
        pop bc
        djnz .wave
        ld hl,skies         ; it starts at dusk, with nothing to see it by yet
        ld de,NOW
        ld bc,17*3
        ldir
        call mix
        ld hl,palette
        call colours
        call paint
        call show_ship
        di
        ld a,$C3            ; ours, before the BIOS's
        ld ($FD9A),a
        ld ($FD9F),a
        ld hl,every_line
        ld ($FD9B),hl
        ld hl,every_frame
        ld ($FDA0),hl
        ld de,$1600         ; interrupt on lines too
        call register
        ld de,$6201
        call register
        ei
        call fm_find
        ld a,0
        jr nc,.psg
        ld a,2
.psg    ld hl,tune
        call music_start
        ei
        ld a,200
        ld (PASSING),a

loop:   call frame
        call music_play
        ld hl,TICKS
        inc (hl)
        ld a,(hl)
        and 3
        jr z,.ship
        dec a
        call z,fade
        jr .hands
.ship   call sail
.hands  xor a
        call GTTRIG
        ld hl,WAS
        cp (hl)
        ld (hl),a
        jr z,.wait
        or a
        jr nz,.later
.wait   ld a,(TICKS)
        and 7
        jr nz,loop
        ld hl,PASSING
        dec (hl)
        jr nz,loop
.later  ld a,150
        ld (PASSING),a
        ld a,(SCENE)
        inc a
        and 3
        ld (SCENE),a
        jr loop

; What time it is changes a little at a time: every colour, one step nearer.
fade:   ld a,(SCENE)
        ld b,a
        inc b
        ld hl,skies-17*3
        ld de,17*3
.find   add hl,de
        djnz .find
        ld de,NOW
        ld b,17*3
.each   ld a,(TICKS)        ; (a third of them each time, or they'd all jump at once)
        rrca
        rrca
        xor b
        and 15
        jr nz,.next
        ld a,(de)
        cp (hl)
        jr z,.next
        inc a
        jr c,.put
        sub 2
.put    ld (de),a
.next   inc hl
        inc de
        djnz .each
; Turns them into what the palette wants.
mix:    ld ix,NOW
        ld hl,SHOWN
        ld de,UNDER
        ld b,BANDS
.band   call pack
        ld (hl),a
        inc hl
        ld (hl),c
        inc hl
        push af             ; stars, if it's dark enough
        ld a,(ix+0)
        add a,(ix+1)
        cp 3
        jr c,.stars
        pop af
        jr .same
.stars  pop af
        ld a,$56
        ld c,5
.same   ld (hl),a
        inc hl
        ld (hl),c
        inc hl
        call dim
        ld (de),a
        inc de
        ld a,c
        ld (de),a
        inc de
        call .on
        djnz .band
        ld hl,HILLS
        ld de,HILLS2
        ld b,2
.hill   call pack
        ld (hl),a
        inc hl
        ld (hl),c
        inc hl
        call dim
        ld (de),a
        inc de
        ld a,c
        ld (de),a
        inc de
        call .on
        djnz .hill
        ret
.on     inc ix
        inc ix
        inc ix
        ret
; Red and blue in A, green in C.
pack:   ld a,(ix+0)
        rlca
        rlca
        rlca
        rlca
        or (ix+2)
        ld c,(ix+1)
        ret
; The same, a bit darker.
dim:    ld a,(ix+1)
        call .less
        ld c,a
        ld a,(ix+2)
        call .less
        push hl
        ld h,a
        ld a,(ix+0)
        call .less
        rlca
        rlca
        rlca
        rlca
        or h
        pop hl
        ret
.less   or a
        ret z
        dec a
        ret

; MARK: The picture's own time

every_frame:
        push af
        xor a
        ld (BAND),a
        ld a,(DRIFT)
        inc a
        ld (DRIFT),a
        ld a,SKY
        ld hl,SHOWN
        call two_colours
        ld hl,HILLS         ; the hills, out of the water
        call two_colours.on
        ld a,WINDOWS        ; the lighthouse, now and then
        out ($99),a
        ld a,$90
        out ($99),a
        ld a,$71
        out ($9A),a
        ld a,6
        out ($9A),a
        ld a,LAMP
        out ($99),a
        ld a,$90
        out ($99),a
        ld a,(JIFFY)
        and 127
        cp 12
        ld a,$33
        ld l,2
        jr nc,.lamp
        ld a,$75
        ld l,7
.lamp   out ($9A),a
        ld a,l
        out ($9A),a
        ld de,$0613         ; the next is when line 6's done
        call register
        pop af
        ret

every_line:
        ld a,1
        out ($99),a
        ld a,$8F
        out ($99),a
        in a,($99)
        rrca
        ld a,0
        out ($99),a
        ld a,$8F
        out ($99),a
        ret nc
        ld a,(BAND)
        inc a
        ld (BAND),a
        cp BANDS
        jr z,water
        add a,a
        add a,a
        ld c,a
        ld b,0
        ld hl,SHOWN
        add hl,bc
        add a,a
        add a,6
        ld d,a
        ld e,$13
        call register
        ld de,$020F         ; it's come a line early, to change the colours once that's off the side
        call register
        ld a,SKY
        out ($99),a
        ld a,$90
        out ($99),a
        ld c,$9A
.side   in a,($99)
        and $20
        jr z,.side
        outi                ; (quickly, as that's not for long)
        outi
        outi
        outi
        ld de,$000F
        jp register

; Puts two colours in the palette from HL, from A on, or going on from there.
two_colours:
        out ($99),a
        ld a,$90
        out ($99),a
.on     ld bc,$049A
        otir
        ret

; The water, which is the sky and the hills upside down, darker and never still.
water:  ld a,2              ; (from here to the bottom it's watching the picture go by)
        out ($99),a
        ld a,$8F
        out ($99),a
.off    in a,($99)
        and $20
        jr z,.off
        ld de,UNDER+BANDS*2-2
        call water_sky
        ld hl,HILLS2
        ld bc,$049A
        otir
        ld a,(DRIFT)
        ld l,a
        ld h,RIPPLE/256
        ld b,212-SHORE-1
.on     in a,($99)
        and $20
        jr nz,.on
.line   in a,($99)          ; until it's off the right-hand side
        and $20
        jr z,.line
        ld a,(hl)
        out ($99),a
        ld a,$92
        out ($99),a
        ld a,l
        add a,5
        ld l,a
        ld a,b              ; every eight lines there's the band above to show
        and 7
        cp 4
        call z,water_sky
.wave   ld a,b              ; and further down, bigger waves
        cp 62
        jr z,.bigger
        cp 31
        jr nz,.back
.bigger inc h
.back   in a,($99)
        and $20
        jr nz,.back
        djnz .line
        xor a
        out ($99),a
        ld a,$92
        out ($99),a
        xor a
        out ($99),a
        ld a,$8F
        out ($99),a
        ret

; The sky, and the stars the same, from DE; which is then at the band above's.
water_sky:
        ld a,SKY
        out ($99),a
        ld a,$90
        out ($99),a
        ld a,(de)
        ld c,a
        out ($9A),a
        inc de
        ld a,(de)
        out ($9A),a
        push af
        ld a,c
        out ($9A),a
        pop af
        out ($9A),a
        dec de
        dec de
        dec de
        ret

; MARK: The ship

sail:   ld hl,TURN
        ld a,(hl)
        or a
        jr z,.go
        dec (hl)
        ret
.go     ld a,(HEADING)
        or a
        ld a,(SHIP)
        jr nz,.back
        inc a
        cp 184
        jr .moved
.back   dec a
        cp 6
.moved  ld (SHIP),a
        jr nz,show_ship
        ld (hl),120
        ld a,(HEADING)
        xor 1
        ld (HEADING),a
; Puts the bay and the ship together out of sight, then shows them.
show_ship:
        ld a,(SHIP)
        and $FE
        ld hl,.clean
        call plan
        ld (CMD),a          ; from there
        call go
        ld hl,.ship
        call plan
        ld a,(SHIP)
        and 1
        add a,4
        ld (CMD+4),a
        call go
        ld hl,.show
        call plan
        ld (CMD+4),a
        jr go
;               from x, y       to x, y         wide, high      colour, way, what
.clean  dw      0,CLEAN,        0,BENCH,        72,36
        db      0,0,$D0
.ship   dw      0,SHIPS,        4,BENCH,        64,36
        db      0,0,$98
.show   dw      0,BENCH,        0,SHIP_Y,       72,36
        db      0,0,$D0
; Gets a command ready, and where the ship is in A.
plan:   ld de,CMD
        ld bc,15
        ldir
        ld a,(SHIP)
        and $FE
        sub 4
        ret

; MARK: The command engine

; Gives it what's at CMD, once it's done what it had.
go:     push hl
        push bc
        push af
        call done
        di
        ld de,$2011         ; from register 32 on
        call register
        ei
        ld hl,CMD
        ld bc,$0F9B
        otir
        pop af
        pop bc
        pop hl
        ret
done:   push de
.wait   di
        ld de,$020F
        call register
        in a,($99)
        push af
        ld de,$000F
        call register
        ei
        pop af
        rrca
        jr c,.wait
        pop de
        ret
; Puts D in the VDP's register E. (With no interrupts, or one could come between.)
register:
        ld a,d
        out ($99),a
        ld a,e
        or $80
        out ($99),a
        ret

; Fills a box: B, C is where, D, E how big, and A its colour. (A size of 0 is 256.)
box:    push hl
        push de
        push bc
        ld hl,CMD+12
        ld (hl),a
        inc hl
        ld (hl),0
        inc hl
        ld (hl),$80
        ld hl,0
        ld (CMD+6),hl
        ld (CMD+10),hl
        ld l,b
        ld (CMD+4),hl
        ld a,c
        ld (CMD+6),a
        ld l,d
        ld a,d
        or a
        jr nz,.wide
        inc h
.wide   ld (CMD+8),hl
        ld a,e
        ld (CMD+10),a
        call go
        pop bc
        pop de
        pop hl
        ret

; Sets the whole palette from HL.
colours:
        di
        xor a
        out ($99),a
        ld a,$90
        out ($99),a
        ld bc,$209A
        otir
        ei
        ret

; Draws everything, once.
paint:  ld bc,0
        ld de,SHORE
        ld a,SKY
        call box
        ld b,60             ; stars
.star   push bc
        call random
        ld b,h
        ld a,l
        and 127
        cp 100
        jr nc,.none
        ld c,a
        ld de,$0101
        ld a,STARS
        call box
.none   pop bc
        djnz .star
        ld hl,moon          ; the moon, a row at a time
        ld c,18
.moon   ld a,(hl)
        inc hl
        or a
        jr z,.risen
        ld d,a
        ld a,190
        sub d
        ld b,a
        ld a,d
        add a,a
        ld d,a
        ld e,1
        ld a,MOON
        call box
        inc c
        jr .moon
.risen  ld b,0              ; the hills, a column at a time
.hills  ld a,b              ; far off
        add a,a
        add a,20
        call sine
        ld c,a
        ld a,b
        ld d,a
        add a,a
        add a,a
        add a,d
        call sine
        srl a
        add a,c
        srl a
        add a,4
        ld l,FAR
        call column
        ld a,b              ; and nearer
        add a,a
        add a,b
        add a,150
        call sine
        ld c,a
        ld a,b
        add a,a
        add a,a
        add a,a
        sub b
        call sine
        srl a
        srl a
        add a,c
        srl a
        srl a
        ld l,NEAR
        call column
        inc b
        jr nz,.hills
        ld hl,light         ; the lighthouse
        ld b,6
.box    push bc
        ld b,(hl)
        inc hl
        ld c,(hl)
        inc hl
        ld d,(hl)
        inc hl
        ld e,(hl)
        inc hl
        ld a,(hl)
        inc hl
        call box
        pop bc
        djnz .box
        ld c,SHORE          ; and all of it, upside down
        ld b,212-SHORE
.mirror push bc
        ld hl,.line
        ld de,CMD
        push bc
        ld bc,15
        ldir
        pop bc
        ld a,c
        ld (CMD+6),a
        ld a,2*SHORE-1
        sub c
        ld (CMD+2),a
        call go
        pop bc
        inc c
        djnz .mirror
        ld hl,.keep         ; keep what's where the ship will be
        ld de,CMD
        ld bc,15
        ldir
        call go
        ld hl,(SHIPS+35)*128 ; the ship itself, and the other way up
        ld (DOWN),hl
        ld hl,ferry
        ld de,SHIPS*128
        ld b,18
.row    push bc
        push de
        call to_video
        ld de,(DOWN)
        push de
        call to_video
        ld bc,32
        add hl,bc
        ex (sp),hl
        ld bc,-128
        add hl,bc
        ld (DOWN),hl
        pop de
        pop hl
        ld bc,128
        add hl,bc
        ex de,hl
        pop bc
        djnz .row
        ld hl,title
        ld de,8*128+4
        jp write
.line   dw 0,0, 0,0, 256,1
        db 0,0,$D0
.keep   dw 0,SHIP_Y, 0,CLEAN, 256,36
        db 0,0,$D0

; How high the hills are, for A of a circle: 1 to 63.
sine:   push hl
        ld hl,sines
        add a,l
        ld l,a
        jr nc,.same
        inc h
.same   ld a,(hl)
        pop hl
        ret
; A column at B, A high from the shore, coloured L.
column: or a
        ret z
        push bc
        ld e,a
        ld a,SHORE
        sub e
        ld c,a
        ld d,1
        ld a,l
        push hl
        ld hl,CMD+12
        ld (hl),a
        ld hl,0
        ld (CMD+10),hl
        ld l,b
        ld (CMD+4),hl
        ld l,c
        ld (CMD+6),hl
        ld l,1
        ld (CMD+8),hl
        ld a,e
        ld (CMD+10),a
        xor a
        ld (CMD+13),a
        ld a,$80
        ld (CMD+14),a
        call go
        pop hl
        pop bc
        ret

; Points the VDP at DE in video memory, to write there.
point:  ld a,d
        rlca
        rlca
        and 3
        di
        out ($99),a
        ld a,$8E
        out ($99),a
        ld a,e
        out ($99),a
        ld a,d
        and $3F
        or $40
        out ($99),a
        ei
        ret
; Copies 32 bytes, 64 dots, from HL to DE.
to_video:
        push bc
        push hl
        call done           ; (it can't draw there at the same time)
        call point
        ld bc,$2098
        otir
        pop hl
        pop bc
        ret

; Writes HL's text, up to 0, at DE. The letters are the MSX's own.
write:  ld a,(hl)
        inc hl
        or a
        ret z
        push hl
        push de
        ld l,a
        ld h,0
        add hl,hl
        add hl,hl
        add hl,hl
        ld bc,($0004)
        add hl,bc
        ld b,8
.row    push bc
        push de
        call done
        call point
        ld c,(hl)
        inc hl
        ld b,3              ; two dots to a byte, six across
.pair   xor a
        rl c
        jr nc,.left
        ld a,LETTERS*16
.left   rl c
        jr nc,.right
        or LETTERS
.right  or a
        jr nz,.put
        ld a,SKY*17
.put    out ($98),a
        djnz .pair
        pop de
        ex de,hl
        ld bc,128
        add hl,bc
        ex de,hl
        pop bc
        djnz .row
        pop de
        inc de
        inc de
        inc de
        pop hl
        jr write

settings:
        db $06,$62,$1F,0,0,0,0,0,$0A,$80,0

title:  db "NIGHT FERRY",0
sorry:  db "Night Ferry needs an MSX2.",0

; Red and blue, then green. The first few are changed all the time.
palette:
        dw $0000,$0013,$0556,$0123,$0012,$0765,$0011,$0777
        dw $0671,$0161,$0675,$0676,$0777,$0777,$0777,$0777

; Where the lighthouse's boxes go: x, y, wide, high, colour.
light:  db 26,96,14,12,NEAR
        db 30,64,6,32,WHITE
        db 30,72,6,6,FUNNEL
        db 30,84,6,6,FUNNEL
        db 28,62,10,2,HULL
        db 31,56,4,6,LAMP

moon:   db 2,5,7,9,10,10,11,12,12,13,13,13,13,13,13,13,13,13,12,12,11,10,10,9,7,5,2,0

; How far from the middle each line of water is, for small waves to big ones.
ripples:
        db 0,0,0,0,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,15,0,0,0
        db 0,0,0,0,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,0,0,0
        db 0,0,15,15,15,15,15,14,14,14,14,14,14,14,13,13,13,13,13,14,14,14,14,14,14,14,15,15,15,15,15,0
        db 0,0,1,1,1,1,1,2,2,2,2,2,2,2,3,3,3,3,3,2,2,2,2,2,2,2,1,1,1,1,1,0
        db 0,0,15,15,14,14,14,13,13,13,12,12,12,12,12,12,12,12,12,12,12,12,12,13,13,13,14,14,14,15,15,0
        db 0,0,1,1,2,2,2,3,3,3,4,4,4,4,4,4,4,4,4,4,4,4,4,3,3,3,2,2,2,1,1,0
; A circle's worth of ups and downs.
sines:
        db 32,33,34,34,35,36,37,37,38,39,40,40,41,42,42,43
        db 44,45,45,46,47,47,48,49,49,50,50,51,52,52,53,53
        db 54,54,55,55,56,56,57,57,58,58,59,59,59,60,60,60
        db 61,61,61,61,62,62,62,62,62,63,63,63,63,63,63,63
        db 63,63,63,63,63,63,63,63,62,62,62,62,62,61,61,61
        db 61,60,60,60,59,59,59,58,58,57,57,56,56,55,55,54
        db 54,53,53,52,52,51,50,50,49,49,48,47,47,46,45,45
        db 44,43,42,42,41,40,40,39,38,37,37,36,35,34,34,33
        db 32,31,30,30,29,28,27,27,26,25,24,24,23,22,22,21
        db 20,19,19,18,17,17,16,15,15,14,14,13,12,12,11,11
        db 10,10,9,9,8,8,7,7,6,6,5,5,5,4,4,4
        db 3,3,3,3,2,2,2,2,2,1,1,1,1,1,1,1
        db 1,1,1,1,1,1,1,1,2,2,2,2,2,3,3,3
        db 3,4,4,4,5,5,5,6,6,7,7,8,8,9,9,10
        db 10,11,11,12,12,13,14,14,15,15,16,17,17,18,19,19
        db 20,21,22,22,23,24,24,25,26,27,27,28,29,30,30,31

; What time it is: fifteen bands of sky from the top, then the far hills and the near.
skies:
.dusk    db 1,1,3, 1,1,3, 2,1,3, 2,1,3, 2,2,4, 3,2,4, 3,2,4, 4,2,4
        db 4,2,4, 5,3,3, 6,3,3, 6,3,3, 6,4,3, 7,4,2, 7,5,2, 2,1,3, 1,0,2
.night   db 0,0,1, 0,0,1, 0,0,1, 0,0,1, 0,0,2, 0,0,2, 0,0,2, 0,0,2
        db 0,0,2, 0,0,2, 0,0,2, 0,1,3, 0,1,3, 0,1,3, 0,1,3, 0,0,1, 0,0,0
.dawn    db 1,2,4, 1,2,4, 2,2,4, 2,2,4, 3,3,5, 3,3,5, 4,3,5, 4,3,5
        db 5,3,5, 5,3,5, 6,4,4, 7,4,4, 7,5,4, 7,5,4, 7,6,4, 3,2,4, 1,1,2
.day     db 1,3,6, 1,3,6, 1,3,6, 2,4,6, 2,4,6, 2,4,7, 2,4,7, 3,5,7
        db 3,5,7, 3,5,7, 4,6,7, 4,6,7, 5,6,7, 5,7,7, 6,7,7, 3,4,5, 1,3,2
; The ferry, which is the same at both ends so that it needn't turn round.
ferry:
        .colours "................................................................"
        .colours "...........................99......99..........................."
        .colours "..........................999......999.........................."
        .colours "..........................999......999.........................."
        .colours "..........................777......777.........................."
        .colours "........................7777777777777777........................"
        .colours ".......................778877887788778877......................."
        .colours ".................7.....777777777777777777.....7................."
        .colours ".................7..777777777777777777777777..7................."
        .colours "................77777777777777777777777777777777................"
        .colours "...........777777887788778877887788778877887788777777..........."
        .colours "...........777777777777777777777777777777777777777777..........."
        .colours ".....777777887788778877887788778877887788778877887788777777....."
        .colours "..777777777777777777777777777777777777777777777777777777777777.."
        .colours "..666666666666666666666666666666666666666666666666666666666666.."
        .colours "...6666666666666666666666666666666666666666666666666666666666..."
        .colours "....99999999999999999999999999999999999999999999999999999999...."
        .colours ".....999999999999999999999999999999999999999999999999999999....."

tune:   db 13
        dw .flute,.bass,.bells,.organ1,.organ2,.organ3,0
.flute  db voice+0,long+2,nA4,nC5,nE5,long+4,nC5,long+2,nA4,long+4,nG4,long+2,nE4,nG4,nA4,nB4
        db long+4,nC5,long+2,nB4,long+4,nA4,long+2,nC5,long+6,nB4,long+4,nGs4,long+2,nE4
        db nF4,nA4,nC5,long+4,nE5,long+2,nD5,nD5,nF5,nE5,long+6,nC5
        db long+2,nA4,nC5,nF5,nE5,nD5,nB4,long+6,nA4,rest
        db long+48,rest                         ; the others go round again without it
        db long+48,rest
        db again : dw .flute
.bass   db voice+1
        db long+4,nA2,long+2,nE2,long+4,nF2,long+2,nC3,long+4,nC3,long+2,nG2,long+4,nG2,long+2,nD3
        db long+4,nA2,long+2,nE2,long+4,nF2,long+2,nC3,long+4,nE2,long+2,nB2,long+4,nE2,long+2,nGs2
        db long+4,nF2,long+2,nC3,long+4,nC3,long+2,nG2,long+4,nD2,long+2,nA2,long+4,nA2,long+2,nE2
        db long+4,nF2,long+2,nC3,long+4,nG2,long+2,nD3,long+4,nA2,long+2,nE2,long+6,nA2
        db again : dw .bass
.bells  db voice+2,long+1
        db play : dw .am
        db play : dw .f
        db play : dw .c
        db play : dw .g
        db play : dw .am
        db play : dw .f
        db play : dw .e
        db play : dw .e
        db play : dw .f
        db play : dw .c
        db play : dw .dmin
        db play : dw .am
        db play : dw .f
        db play : dw .g
        db play : dw .am
        db play : dw .am
        db again : dw .bells
.am     db nA4,nE5,nA5,nC6,nA5,nE5,back
.f      db nA4,nF5,nA5,nC6,nA5,nF5,back
.c      db nG4,nE5,nG5,nC6,nG5,nE5,back
.g      db nG4,nD5,nG5,nB5,nG5,nD5,back
.e      db nGs4,nE5,nGs5,nB5,nGs5,nE5,back
.dmin   db nA4,nD5,nF5,nA5,nF5,nD5,back
.organ1 db voice+3,long+6,nA3,nA3,nG3,nG3,nA3,nA3,nGs3,nGs3,nA3,nG3,nA3,nA3,nA3,nG3,nA3,nA3
        db again : dw .organ1
.organ2 db voice+3,long+6,nC4,nC4,nC4,nB3,nC4,nC4,nB3,nB3,nC4,nC4,nD4,nC4,nC4,nB3,nC4,nC4
        db again : dw .organ2
.organ3 db voice+3,long+6,nE4,nF4,nE4,nD4,nE4,nF4,nE4,nE4,nF4,nE4,nF4,nE4,nF4,nD4,nE4,nE4
        db again : dw .organ3

;          wave, FM, loud, fade, to, vibrato
voices: db 0,$40,13,18,9,1
        db 0,$E0,14,16,7,0
        db 0,$C0,10,8,3,0
        db 0,$90,8,40,6,0
waves:

        include "lib/music.asm"
