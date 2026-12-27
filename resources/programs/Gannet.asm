; GANNET: feed the chicks before the sun goes down.
;
; For any MSX with 16K: cursor keys and space, or a joystick. Fly over the
; sea, fold your wings and drop on a fish, and take it back to the nest. You
; can carry three, and three at once are worth far more than one at a time.
; Jellyfish sting. From the second day there's a skua about, who'd rather
; have your fish than catch any.

VRAM_NAMES   equ $1800
VRAM_COLOURS equ $2000
VRAM_SPRITES equ $1B00
VRAM_SHAPES  equ $3800

SURFACE equ 80              ; where the sea starts
FLOOR   equ 172
AWAY    equ 220             ; for what isn't there, off the bottom
FISHES  equ 5
JELLIES equ 2

; Tiles, after the letters.
T_SKY   equ 128
T_WAVE  equ 129
T_SEA   equ 131
T_FLECK equ 132
T_SAND  equ 133
T_WEED  equ 134
T_ROCK  equ 135
T_GRASS equ 136
T_CHICK equ 137             ; and its beak open
T_NEST  equ 139
T_HEART equ 140
T_CATCH equ 141
T_CLOUD equ 142             ; three of them
TILES   equ 17

; Sprites' shapes. The same ones facing left are SHAPES on.
S_UP    equ 0               ; wings up, and the dark parts of that
S_DOWN  equ 2
S_DIVE  equ 4
S_FISH  equ 6
S_SKUA  equ 7               ; and wings down
S_JELLY equ 9               ; and squeezed
S_SUN   equ 11
S_SPLASH equ 12
SHAPES  equ 13

enum $C000
SEED    dw
SCORE   ds 3                ; two digits to a byte, the big ones first
BEST    ds 3
LIVES   db
DAY     db
WANTED  db                  ; how many fish the chicks still want
CATCH   db                  ; how many are in the beak
SUN     db                  ; how far across the sky it is
SUN_IN  db                  ; frames until it moves
CLOCK   db                  ; frames
X       db                  ; the gannet
Y       db
SPEED_Y db                  ; down is more than 0
LEFT    db                  ; facing that way
STATE   db                  ; 0 flying, 1 diving, 2 coming up, 3 stung
WAITING db
STICK   db
FIRE    db
WAS     db
SPLASH  ds 3                ; where, and for how long
GULP    db                  ; the chicks are eating
FISH    ds FISHES*4         ; x, y, how fast (signed), and how long it's been gone
JELLY   ds JELLIES*4        ; x, y, which way, and its own clock
SKUA    ds 4                ; x, y, how fast, and how long until the next
SHOWN   ds 14*4             ; sprites, as they'll go to video memory
FX_WAVE dw                  ; the noise being made: its period,
FX_STEP dw                  ;   how that changes,
FX_LEFT db                  ;   and for how long
SHAPE   ds 32
WAVE    ds 8
MUSIC   ds 8+6*16
ende

        include "lib/start.asm"

main:   xor a
        ld (CLIKSW),a
        inc a
        ld (BDRCLR),a
        ld a,(RG1SAV)       ; sprites of 16 by 16
        or 2
        ld (RG1SAV),a
        call INIGRP
        call DISSCR
        call pictures
        ld hl,rolling
        ld de,WAVE
        ld bc,8
        ldir
        ld hl,(JIFFY)
        ld a,l
        or 1
        ld l,a
        ld (SEED),hl
        ld a,$50
        ld (BEST+2),a
        ld a,$01
        ld (BEST+1),a

; MARK: The title

title:  call scenery
        ld hl,name
        ld de,VRAM_NAMES+32*3+12
        call print
        ld hl,how
        ld de,VRAM_NAMES+32*13+5
        call print
        ld hl,how2
        ld de,VRAM_NAMES+32*15+5
        call print
        ld hl,press
        ld de,VRAM_NAMES+32*18+9
        call print
        call no_sprites
        ld a,1
        ld (DAY),a
        call new_day
        ld a,3
        ld (LIVES),a
        call status
        ld hl,tune
        xor a
        call music_start
        call ENASCR
.wait   call tick
        call swim           ; (the sea goes on without you)
        call show
        ld a,(FIRE)
        or a
        jr z,.wait

        ld hl,SCORE
        ld b,3
.clear  ld (hl),0
        inc hl
        djnz .clear
        ld a,1
        ld (DAY),a
        call scenery

; MARK: The game

morning:
        call new_day
        call status
        ld hl,day_text
        ld de,VRAM_NAMES+32*6+12
        call print
        ld a,(DAY)
        call digits
        ld b,90
.wait   push bc
        call tick
        call swim
        call show
        pop bc
        djnz .wait
        ld de,VRAM_NAMES+32*6+12
        ld hl,no_text
        call print
playing:
        call tick
        call sunset
        jp c,dark
        call swim
        call gannet
        call skua
        call feed
        call show
        ld a,(WANTED)
        or a
        jr nz,playing

; They've had enough: whatever's left of the day's worth something.
        ld hl,full_text
        ld de,VRAM_NAMES+32*6+8
        call print
.bonus  call tick
        call show
        ld a,(SUN)
        cp 232
        jr nc,.done
        add a,8
        ld (SUN),a
        ld bc,$0010
        call points
        ld hl,300
        ld de,-6
        ld a,3
        call noise
        ld b,4
.slow   call frame
        djnz .slow
        jr .bonus
.done   ld b,60
.rest   push bc
        call tick
        pop bc
        djnz .rest
        ld hl,no_text
        ld de,VRAM_NAMES+32*6+8
        call print
        ld hl,DAY
        ld a,(hl)
        cp 99
        jp z,morning
        inc (hl)
        jp morning

dark:   ld hl,dark_text
        ld de,VRAM_NAMES+32*6+7
        call print
        ld hl,200
        ld de,12
        ld a,40
        call noise
        ld b,100
.wait   push bc
        call tick
        pop bc
        djnz .wait
        ld hl,no_text
        ld de,VRAM_NAMES+32*6+7
        call print
        call lose
        jp nz,morning
        jr over

; One life gone: none left if Z.
lose:   ld hl,LIVES
        dec (hl)
        push af
        call status
        pop af
        ret

over:   ld hl,over_text
        ld de,VRAM_NAMES+32*6+11
        call print
        call music_stop
        ld hl,SCORE         ; is it the best yet?
        ld de,BEST
        ld b,3
.digit  ld a,(de)
        cp (hl)
        jr c,.best
        jr nz,.not
        inc hl
        inc de
        djnz .digit
        jr .not
.best   ld hl,SCORE
        ld de,BEST
        ld bc,3
        ldir
        call status
        ld hl,best_text
        ld de,VRAM_NAMES+32*8+8
        call print
.not    ld b,200
.wait   push bc
        call tick
        call swim
        call show
        pop bc
        djnz .wait
        jp title

; MARK: Every frame

tick:   call frame
        ld hl,CLOCK
        inc (hl)
        call music_play
        call noises
        call waves_go
; Reads whichever stick's being used. FIRE is only for the moment it's pressed.
        xor a
        call GTSTCK
        or a
        jr nz,.stick
        inc a
        call GTSTCK
.stick  ld (STICK),a
        xor a
        call GTTRIG
        or a
        jr nz,.fire
        inc a
        call GTTRIG
.fire   ld b,a
        ld hl,WAS
        ld a,(hl)
        cpl
        and b
        ld (FIRE),a
        ld (hl),b
        ret

; The sun goes across, in about a minute. Carry's set when it's gone.
sunset: ld hl,SUN_IN
        dec (hl)
        ret nz
        ld a,(DAY)          ; (and a little quicker every day)
        cp 10
        jr c,.day
        ld a,10
.day    ld b,a
        ld a,20
        sub b
        ld (hl),a
        ld hl,SUN
        inc (hl)
        ld a,(hl)
        cp 240
        ccf
        ret

new_day:
        xor a
        ld (CATCH),a
        ld (SPEED_Y),a
        ld (LEFT),a
        ld (STATE),a
        ld (GULP),a
        ld (SPLASH+2),a
        call chicks
        ld a,1
        ld (SUN_IN),a
        ld a,24
        ld (SUN),a
        ld a,60
        ld (X),a
        ld a,40
        ld (Y),a
        ld a,(DAY)          ; five fish on the first, and two more each time
        add a,a
        add a,3
        cp 21
        jr c,.some
        ld a,21
.some   ld (WANTED),a
        ld ix,FISH
        ld b,FISHES
.fish   push bc
        call new_fish
        call random         ; (they start anywhere)
        ld a,h
        and 127
        add a,60
        ld (ix+0),a
        ld de,4
        add ix,de
        pop bc
        djnz .fish
        ld ix,JELLY
        ld b,JELLIES
        ld c,90
.jelly  push bc
        ld (ix+0),c
        call random
        ld a,h
        and 63
        add a,100
        ld (ix+1),a
        ld (ix+2),1
        ld (ix+3),l
        ld de,4
        add ix,de
        pop bc
        ld a,c
        add a,100
        ld c,a
        djnz .jelly
        ld a,AWAY
        ld (SKUA+1),a
        ld a,200
        ld (SKUA+3),a
        jp status

; Another fish, from one side or the other.
new_fish:
        ld (ix+3),0
        call random
        ld a,h
        and 63
        add a,100
        ld (ix+1),a
        ld a,l
        and 1
        inc a
        bit 7,l
        ld b,240
        jr z,.left
        ld b,48
        ld c,a
        jr .put
.left   neg
        ld c,a
.put    ld (ix+0),b
        ld (ix+2),c
        ret

; MARK: What lives in the sea

swim:   ld ix,FISH
        ld b,FISHES
.fish   push bc
        ld a,(ix+3)
        or a
        jr z,.here
        dec (ix+3)
        call z,new_fish
        jr .next
.here   ld a,(CLOCK)
        and 1
        jr z,.next
        ld a,(ix+0)
        add a,(ix+2)
        ld (ix+0),a
        cp 44
        jr c,.gone
        cp 244
        jr nc,.gone
        call random         ; and up and down a little, when it feels like it
        ld a,h
        and 15
        jr nz,.next
        ld a,l
        and 2
        dec a
        add a,(ix+1)
        cp 96
        jr c,.next
        cp FLOOR
        jr nc,.next
        ld (ix+1),a
        jr .next
.gone   ld (ix+3),40
.next   ld de,4
        add ix,de
        pop bc
        djnz .fish
        ld ix,JELLY
        ld b,JELLIES
.jelly  inc (ix+3)
        ld a,(ix+3)
        and 3
        jr nz,.still
        ld a,(ix+1)
        add a,(ix+2)
        ld (ix+1),a
        cp 98
        jr c,.turn
        cp FLOOR
        jr c,.drift
.turn   ld a,(ix+2)
        neg
        ld (ix+2),a
.drift  ld a,(ix+3)
        and 7
        jr nz,.still
        inc (ix+0)
        jr nz,.still
        ld (ix+0),40        ; (right round, and out from under the cliff)
.still  ld de,4
        add ix,de
        djnz .jelly
        ret

; MARK: The bird

gannet: ld a,(STATE)
        or a
        jr z,.fly
        dec a
        jp z,.dive
        dec a
        jp z,.rise
        ld hl,WAITING       ; stung: it sinks
        dec (hl)
        jr z,.back
        ld a,(hl)
        and 1
        ret z
        ld hl,Y
        ld a,(hl)
        cp FLOOR
        ret nc
        inc (hl)
        ret
.back   pop hl              ; (and `playing` doesn't get this back)
        call lose
        jp z,over
        xor a
        ld (STATE),a
        ld (CATCH),a
        ld a,60
        ld (X),a
        ld a,40
        ld (Y),a
        call status
        jp playing

.fly    call .steer
        ld a,(STICK)        ; up and down
        ld hl,Y
        cp 8
        jr z,.up
        dec a
        cp 2
        jr nc,.level
.up     ld a,(hl)
        cp 20
        jr c,.dropped
        dec (hl)
        jr .dropped
.level  ld a,(STICK)
        sub 4
        cp 3
        jr nc,.dropped
        ld a,(hl)
        cp 62
        jr nc,.dropped
        inc (hl)
.dropped
        ld a,(FIRE)
        or a
        ret z
        ld a,(X)            ; (not onto the cliff)
        cp 44
        ret c
        ld a,1
        ld (STATE),a
        ld a,2
        ld (SPEED_Y),a
        ld hl,120
        ld de,5
        ld a,24
        jp noise

.dive   call .drift
        ld a,(Y)
        ld c,a
        ld hl,SPEED_Y
        add a,(hl)
        ld (Y),a
        cp SURFACE-8
        jr nc,.wet
        ld a,(CLOCK)        ; faster and faster,
        and 7
        ret nz
        ld a,(hl)
        cp 6
        ret nc
        inc (hl)
        ret
.wet    ld b,a
        ld a,c
        cp SURFACE-8
        ld a,b
        jr nc,.under
        call splash
        ld hl,SPEED_Y
.under  call catch
        ld a,(CLOCK)        ; and then slower
        and 7
        ret nz
        ld hl,SPEED_Y
        dec (hl)
        jr z,.float
        ld a,(Y)
        cp FLOOR
        ret c
.float  ld a,2
        ld (STATE),a
        ret

.rise   call .drift
        call catch
        ld a,(STATE)
        cp 2
        ret nz
        ld hl,Y
        dec (hl)
        dec (hl)
        ld a,(hl)
        cp SURFACE-14
        ret nc
        xor a
        ld (STATE),a
        ld a,(hl)
        jp splash

; Left and right: quickly in the air, slowly on the way down.
.steer  call .way
        ret z
        ld a,(hl)
        add a,c
        add a,c
        jr .put
.drift  call .way
        ret z
        ld a,(hl)
        add a,c
.put    cp 6
        ret c
        cp 238
        ret nc
        ld b,a              ; the cliff's in the way, low down
        ld a,(Y)
        cp 50
        ld a,b
        jr c,.clear
        cp 38
        ret c
.clear  ld (hl),a
        ret
.way    ld hl,LEFT
        ld a,(STICK)
        ld c,0
        cp 2
        ret c               ; (which is never Z with 0, and is with 1: up)
        cp 5
        jr c,.right
        jr z,.none
        ld c,-1
        ld (hl),1
        jr .got
.right  ld c,1
        ld (hl),0
.got    ld hl,X
        ld a,c
        or a
        ret
.none   xor a
        ret

splash: ld a,(X)
        ld (SPLASH),a
        ld a,SURFACE-10
        ld (SPLASH+1),a
        ld a,14
        ld (SPLASH+2),a
        ld hl,-20           ; (the ones below 0 are a rush of noise)
        ld de,1
        ld a,14
        jp noise

; Anything where the bird is, under the water.
catch:  ld ix,FISH
        ld b,FISHES
.fish   ld a,(ix+3)
        or a
        jr nz,.next
        call near
        jr nc,.next
        ld a,(CATCH)
        cp 3
        jr nc,.next
        inc a
        ld (CATCH),a
        ld (ix+3),60
        push bc
        ld hl,220
        ld de,-14
        ld a,10
        call noise
        call status
        pop bc
.next   ld de,4
        add ix,de
        djnz .fish
        ld ix,JELLY
        ld b,JELLIES
.jelly  call near
        jr c,.stung
        ld de,4
        add ix,de
        djnz .jelly
        ret
.stung  ld a,3
        ld (STATE),a
        ld a,70
        ld (WAITING),a
        ld hl,300
        ld de,40
        ld a,30
        jp noise

; Carry's set if what's at IX is within a few dots of the bird.
near:   ld a,(X)
        sub (ix+0)
        jr nc,.x
        neg
.x      cp 11
        ret nc
        ld a,(Y)
        sub (ix+1)
        jr nc,.y
        neg
.y      cp 10
        ret

; The skua goes over, now and then, from the second day.
skua:   ld a,(DAY)
        cp 2
        ret c
        ld ix,SKUA
        ld a,(ix+3)
        or a
        jr z,.fly
        dec (ix+3)
        ret nz
        ld (ix+0),240
        ld (ix+2),-2
        ld a,(Y)            ; (it's seen you)
        cp 64
        jr c,.high
        ld a,40
.high   ld (ix+1),a
        ret
.fly    ld a,(ix+0)
        add a,(ix+2)
        ld (ix+0),a
        cp 40
        jr c,.gone
        ld a,(CATCH)
        or a
        ret z
        ld a,(STATE)
        or a
        ret nz
        call near
        ret nc
        xor a               ; and that's your lunch
        ld (CATCH),a
        call status
        ld hl,500
        ld de,-12
        ld a,30
        jp noise
.gone   ld (ix+1),AWAY
        call random
        ld a,h
        and 127
        add a,80
        ld (ix+3),a
        ret

; At the nest, with something for them?
feed:   ld hl,GULP
        ld a,(hl)
        or a
        jr z,.idle
        dec (hl)
        ret nz
        call chicks
.idle   ld a,(CATCH)
        or a
        ret z
        ld a,(X)
        cp 42
        ret nc
        ld a,(Y)
        cp 48
        ret nc
        ld a,(CATCH)
        ld b,a
        ld hl,WANTED        ; (more than they want's as good as what they want)
        ld a,(hl)
        sub b
        jr nc,.enough
        xor a
.enough ld (hl),a
        xor a
        ld (CATCH),a
        ld a,b
        ld bc,$0010
        dec a
        jr z,.points
        ld bc,$0030
        dec a
        jr z,.points
        ld bc,$0100
.points call points
        call status
        ld a,30
        ld (GULP),a
        ld hl,140
        ld de,-3
        ld a,30
        call noise
; The chicks' beaks: open while they're eating.
chicks: ld a,(GULP)
        or a
        ld a,T_CHICK
        jr z,.shut
        inc a
.shut   ld hl,VRAM_NAMES+32*4+1
        call WRTVRM
        inc hl
        jp WRTVRM

; Adds BC to the score.
points: ld hl,SCORE+2
        ld a,(hl)
        add a,c
        daa
        ld (hl),a
        dec hl
        ld a,(hl)
        adc a,b
        daa
        ld (hl),a
        dec hl
        ld a,(hl)
        adc a,0
        daa
        ld (hl),a

; MARK: What's shown

status: ld hl,status_text
        ld de,VRAM_NAMES
        call print
        ld hl,best_label
        ld de,VRAM_NAMES+32
        call print
        ld de,VRAM_NAMES+6
        ld hl,SCORE
        call number
        ld de,VRAM_NAMES+32+6
        ld hl,BEST
        call number
        ld de,VRAM_NAMES+19
        ld a,(WANTED)
        call digits
        ld hl,VRAM_NAMES+32+18
        ld a,(CATCH)
        ld c,T_CATCH
        call .some
        ld hl,VRAM_NAMES+28
        ld a,(LIVES)
        ld c,T_HEART
; Three places, with so many of something in them.
.some   ld b,3
.each   or a
        push af
        ld a,c
        jr nz,.is
        ld a,32
.is     call WRTVRM
        inc hl
        pop af
        jr z,.none
        dec a
.none   djnz .each
        ret

; The six digits at HL, and the two in A (as an ordinary number), at DE.
number: ld b,3
.pair   ld a,(hl)
        call pair
        inc hl
        djnz .pair
        ret
digits: ld c,0
.tens   sub 10
        jr c,.units
        inc c
        jr .tens
.units  add a,10
        ld b,a
        ld a,c
        rlca
        rlca
        rlca
        rlca
        or b
pair:   push af
        rrca
        rrca
        rrca
        rrca
        call .digit
        pop af
.digit  and 15
        add a,"0"
        ex de,hl
        call WRTVRM
        inc hl
        ex de,hl
        ret

no_sprites:
        ld hl,VRAM_SPRITES
        ld a,208
        jp WRTVRM

; Works out all the sprites, and gives them to the VDP. It only shows four on a
; line, so everything but the bird takes turns to be in front.
show:   ld hl,SHOWN
        ld a,(STATE)
        ld c,S_DIVE*4
        cp 1
        jr z,.bird
        cp 2
        jr z,.bird
        cp 3
        jr z,.stung
        ld a,(CLOCK)
        bit 3,a
        ld c,S_UP*4
        jr z,.bird
        ld c,S_DOWN*4
        jr .bird
.stung  ld a,(CLOCK)
        and 2
        ld c,S_DIVE*4
        jr z,.bird
        ld c,S_UP*4
.bird   ld a,(LEFT)
        or a
        ld a,c
        jr z,.right
        add a,SHAPES*4
.right  ld c,a
        ld a,(Y)
        ld d,a
        ld a,(X)
        ld e,a
        ld b,15
        call .put
        ld a,c
        add a,4
        ld c,a
        ld b,1
        call .put
        ld ix,FISH          ; fish: silver, or gold for the quick ones
        ld b,FISHES
.fish   push bc
        ld d,AWAY
        ld a,(ix+3)
        or a
        jr nz,.no
        ld d,(ix+1)
.no     ld e,(ix+0)
        ld a,(ix+2)
        ld b,14
        bit 0,a
        jr nz,.slow
        ld b,10
.slow   ld c,S_FISH*4
        rla
        jr nc,.swims
        ld c,(S_FISH+SHAPES)*4
.swims  call .put
        ld de,4
        add ix,de
        pop bc
        djnz .fish
        ld ix,JELLY
        ld b,JELLIES
.jelly  push bc
        ld d,(ix+1)
        ld e,(ix+0)
        ld a,(ix+3)
        and 32
        ld c,S_JELLY*4
        jr z,.open
        ld c,(S_JELLY+1)*4
.open   ld b,13
        call .put
        ld de,4
        add ix,de
        pop bc
        djnz .jelly
        ld ix,SKUA
        ld d,(ix+1)
        ld e,(ix+0)
        ld a,(CLOCK)
        and 8
        ld c,(S_SKUA+SHAPES)*4
        jr z,.flap
        ld c,(S_SKUA+1+SHAPES)*4
.flap   ld b,6
        call .put
        ld a,(SUN)          ; the sun: up, over and down
        ld e,a
        sub 128
        jr nc,.after
        neg
.after  rrca
        rrca
        and 63
        add a,14
        ld d,a
        ld c,S_SUN*4
        ld b,11
        call .put
        ld a,(SPLASH+2)
        ld d,AWAY
        or a
        jr z,.dry
        dec a
        ld (SPLASH+2),a
        ld a,(SPLASH+1)
        ld d,a
.dry    ld a,(SPLASH)
        ld e,a
        ld c,S_SPLASH*4
        ld b,15
        call .put
        ld d,AWAY            ; and what's in its beak
        ld a,(CATCH)
        or a
        jr z,.empty
        ld a,(Y)
        add a,9
        ld d,a
.empty  ld a,(X)
        ld e,a
        ld b,14
        ld c,S_FISH*4
        call .put
; The bird's two first; the other twelve from a different one each time.
        ld hl,SHOWN
        ld de,VRAM_SPRITES
        ld bc,8
        call LDIRVM
        ld a,(CLOCK)
        and 7
        add a,a
        add a,a
        ld c,a
        ld b,0
        ld hl,SHOWN+8
        add hl,bc
        push bc
        ld a,48
        sub c
        ld c,a
        push bc
        ld de,VRAM_SPRITES+8
        call LDIRVM
        pop hl
        ld de,VRAM_SPRITES+8
        add hl,de
        ex de,hl
        pop bc
        ld hl,SHOWN+8
        ld a,b
        or c
        call nz,LDIRVM
        ld hl,VRAM_SPRITES+56
        ld a,208
        jp WRTVRM
; One: D down, E across, C its shape and B its colour.
.put    ld (hl),d
        dec (hl)            ; (they're shown a line further down than they say)
        inc hl
        ld (hl),e
        inc hl
        ld (hl),c
        inc hl
        ld (hl),b
        inc hl
        ret

; The top of the sea rolls by, a dot at a time.
waves_go:
        ld a,(CLOCK)
        and 7
        ret nz
        ld hl,WAVE
        ld b,8
.row    rrc (hl)
        inc hl
        djnz .row
        ld hl,WAVE
        ld de,$800+T_WAVE*8
        ld bc,8
        jp LDIRVM

; Everything that stays where it is.
scenery:
        ld hl,VRAM_NAMES
        ld bc,64
        ld a,32
        call FILVRM
        ld hl,VRAM_NAMES+64
        ld bc,8*32
        ld a,T_SKY
        call FILVRM
        ld hl,VRAM_NAMES+32*10
        ld bc,32
        ld a,T_WAVE
        call FILVRM
        ld hl,VRAM_NAMES+32*11
        ld bc,12*32
        ld a,T_SEA
        call FILVRM
        ld b,24             ; flecks of light in the water
.fleck  push bc
        call random
        ld a,h
        and 1
        ld h,a
        ld de,VRAM_NAMES+32*12
        add hl,de
        ld a,T_FLECK
        call WRTVRM
        pop bc
        djnz .fleck
        ld hl,VRAM_NAMES+32*23
        ld bc,32
        ld a,T_SAND
        call FILVRM
        ld hl,VRAM_NAMES+32*22+6
        ld b,6
.weed   ld a,T_WEED
        call WRTVRM
        ld de,4
        add hl,de
        djnz .weed
        ld hl,VRAM_NAMES+32*5 ; the cliff
        ld b,4
        ld a,T_GRASS
.grass  call WRTVRM
        inc hl
        djnz .grass
        ld hl,VRAM_NAMES+32*6
        ld b,17
.rock   push bc
        push hl
        ld b,4
        ld a,T_ROCK
.across call WRTVRM
        inc hl
        djnz .across
        pop hl
        ld de,32
        add hl,de
        pop bc
        djnz .rock
        ld hl,VRAM_NAMES+32*4
        ld a,T_NEST
        call WRTVRM
        ld hl,VRAM_NAMES+32*4+3
        call WRTVRM
        ld hl,clouds
.cloud  ld e,(hl)
        inc hl
        ld d,(hl)
        inc hl
        ld a,d
        or e
        jp z,chicks
        push hl
        ld hl,cloud
        call print
        pop hl
        jr .cloud

; MARK: Noises

; Starts one: its period in HL, or a rush if that's below 0; DE to add each
; frame; and A frames of it. It has the PSG's third voice.
noise:  ld (FX_WAVE),hl
        ld (FX_STEP),de
        ld (FX_LEFT),a
        ld a,3
        ld (HUSH),a
        ret
noises: ld a,(FX_LEFT)
        or a
        ret z
        dec a
        ld (FX_LEFT),a
        jr z,.over
        cp 13
        jr c,.loud
        ld a,13
.loud   ld e,a
        ld a,10
        call psg
        ld hl,(FX_WAVE)
        push hl
        ld de,(FX_STEP)
        add hl,de
        ld (FX_WAVE),hl
        pop hl
        bit 7,h
        jr nz,.rush
        ld e,l
        ld a,4
        call psg
        ld e,h
        ld a,5
        call psg
        ld e,%10111000
.mix    ld a,7
        jp psg
.rush   ld a,l
        neg
        ld e,a
        ld a,6
        call psg
        ld e,%10011100
        jr .mix
.over   ld e,0
        ld a,10
        call psg
        xor a
        ld (HUSH),a
        ld e,%10111000
        jr .mix

; MARK: Pictures

pictures:
        ld hl,0
        call letters
        ld hl,VRAM_COLOURS
        ld bc,$400
        ld a,$F1
        call fill_thirds
        ld hl,tiles
        ld de,T_SKY*8
        ld bc,TILES*8
        call thirds
        ld hl,tints
        ld de,VRAM_COLOURS+T_SKY*8
        ld bc,TILES*8
        call thirds
        ld hl,VRAM_COLOURS+$800+32*8 ; (words over the sea have that behind them)
        ld bc,96*8
        ld a,$F4
        call FILVRM
        ld hl,VRAM_COLOURS+$1000+32*8
        ld bc,96*8
        ld a,$F4
        call FILVRM
; Sprites are drawn a row at a time here, but the VDP wants the left half first:
; and the same again, the other way round.
        ld hl,shapes
        ld de,VRAM_SHAPES
        ld b,SHAPES
.shape  push bc
        push de
        push hl
        ld ix,SHAPE
        ld b,16
.row    ld a,(hl)
        ld (ix+0),a
        inc hl
        ld a,(hl)
        ld (ix+16),a
        inc hl
        inc ix
        djnz .row
        call .send
        pop hl
        ld ix,SHAPE
        ld b,16
.turned ld a,(hl)
        call flip
        ld (ix+16),a
        inc hl
        ld a,(hl)
        call flip
        ld (ix+0),a
        inc hl
        inc ix
        djnz .turned
        ex (sp),hl
        push hl
        ld de,SHAPES*32
        add hl,de
        ex de,hl
        call .send
        pop hl
        ld de,32
        add hl,de
        ex de,hl
        pop hl
        pop bc
        djnz .shape
        ret
.send   push hl
        ld hl,SHAPE
        ld bc,32
        call LDIRVM
        pop hl
        ret
flip:   push bc
        ld b,8
.bit    rla
        rr c
        djnz .bit
        ld a,c
        pop bc
        ret

status_text:
        db "SCORE         FEED      ",0
best_label: db "BEST",0
name:   db "G A N N E T",0
how:    db "Cursors to fly, space",0
how2:   db "to dive. Feed the chicks",0
press:  db "Space to start",0
day_text: db "DAY ",0
no_text:  db T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,T_SKY,0
full_text: db "They're full!",0
dark_text: db "Too dark to fish",0
over_text: db "GAME OVER",0
best_text: db "The best yet!",0

clouds: dw VRAM_NAMES+32*7+9,VRAM_NAMES+32*4+22,VRAM_NAMES+32*8+26,0
cloud:  db T_CLOUD,T_CLOUD+1,T_CLOUD+2,0

tiles:  ds 8                ; sky
        ds 16               ; waves are always moving: see `rolling`
        ds 8                ; sea
        .dots "........","........","........","..####..","........","........","........","........"
        .dots "........","........",".#......","###..##.","########","########","########","########"
        .dots "...#....","..#.....","..##....","...##.#.","....###.","...##...","..##....","..##...."
        .dots "##.#####","#..####.","##.###..","########","###.####",".##..###","########","#####.##"
        .dots "#..#..#.","##.##.##","########","########","########","##.#####","####.###","########"
        .dots "...##...","..####..","..#.###.","..####..","...##...","..####..",".######.",".######."
        .dots "#..##..#","##.##.##",".######.","..#.##..","..####..","..####..",".######.",".######."
        .dots "........","........","........","........","#.#..#.#",".#.##.#.","########",".######."
        .dots "........",".##.##..","#######.","#######.",".#####..","..###...","...#....","........"
        .dots "........","..###..#",".####.##","########",".####.##","..###..#","........","........"
        .dots "........","........","......##","....####","..######",".#######","..######","........"
        .dots "........","..####..",".######.","########","########","########","########","........"
        .dots "........","........","##......","####....","#######.","########","######..","........"
; What colours each of those has: ink, then paper.
tints:  db $77,$77,$77,$77,$77,$77,$77,$77
        db $47,$47,$47,$47,$47,$47,$47,$47,$47,$47,$47,$47,$47,$47,$47,$47
        db $44,$44,$44,$44,$44,$44,$44,$44
        db $54,$54,$54,$54,$54,$54,$54,$54
        db $A4,$A4,$A4,$A4,$A4,$A4,$A4,$A4
        db $C4,$C4,$24,$24,$24,$C4,$C4,$C4
        db $E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1
        db $37,$27,$27,$C1,$C1,$E1,$E1,$E1
        db $F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7
        db $A7,$A7,$F7,$F7,$F7,$F7,$F7,$F7
        db $67,$67,$67,$67,$67,$67,$67,$67
        db $81,$81,$81,$81,$81,$81,$81,$81
        db $E1,$E1,$E1,$E1,$E1,$E1,$E1,$E1
        db $F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7,$F7

; The surface, before it starts moving.
rolling:
        .dots "........","........","...#....","..###..#","########","########","########","########"

shapes:
        .dots "........##......"      ; wings up
        .dots ".......###......"
        .dots ".......###......"
        .dots "......####......"
        .dots "......####......"
        .dots ".....#####......"
        .dots ".....#####..##.."
        .dots "#...######.####."
        .dots "###############."
        .dots ".#############.."
        .dots "...#########...."
        .dots ".....#####......"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"

        .dots "........##......"
        .dots ".......###......"
        .dots ".......##......."
        .dots "......##........"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "#...........#..."
        .dots "##............##"
        .dots "..............##"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"

        .dots "................"      ; wings down
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "............##.."
        .dots "#..........####."
        .dots "###############."
        .dots ".#############.."
        .dots "..###########..."
        .dots ".....######....."
        .dots ".....#####......"
        .dots "......####......"
        .dots "......###......."
        .dots ".......##......."
        .dots ".......#........"

        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "#...........#..."
        .dots "##............##"
        .dots "..............##"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "......##........"
        .dots "......###......."
        .dots ".......##......."
        .dots ".......#........"

        .dots ".......##......."      ; diving
        .dots "......####......"
        .dots "......####......"
        .dots ".....######....."
        .dots "...#.######.#..."
        .dots "...##########..."
        .dots "...##########..."
        .dots "....########...."
        .dots "....########...."
        .dots ".....######....."
        .dots ".....######....."
        .dots "......####......"
        .dots "......####......"
        .dots ".......##......."
        .dots ".......##......."
        .dots "................"

        .dots ".......##......."
        .dots ".......##......."
        .dots "...#........#..."
        .dots "...##......##..."
        .dots "...##......##..."
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots ".......#........"
        .dots "................"
        .dots ".......##......."
        .dots ".......##......."
        .dots ".......##......."

        .dots "................"      ; a fish
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "......###......."
        .dots "##..#######....."
        .dots "############.#.."
        .dots ".############..."
        .dots "############...."
        .dots "##..#######....."
        .dots "......##........"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"

        .dots "...##..........."      ; the skua
        .dots "...###.........."
        .dots "....###........."
        .dots "....####........"
        .dots ".....####......."
        .dots ".....####...##.."
        .dots "#....#####.#.##."
        .dots "##.############."
        .dots ".############.#."
        .dots "...#########...."
        .dots ".....####......."
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"

        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "............##.."
        .dots "#..........#.##."
        .dots "##.############."
        .dots ".############.#."
        .dots "...#########...."
        .dots ".....####......."
        .dots "....####........"
        .dots "....###........."
        .dots "...###.........."
        .dots "...##..........."
        .dots "................"

        .dots "................"      ; a jellyfish
        .dots ".....######....."
        .dots "...##########..."
        .dots "..####.##.####.."
        .dots "..############.."
        .dots "..############.."
        .dots "..#.##.##.##.#.."
        .dots "..#..#..#..#.#.."
        .dots "...#.#..#..#.#.."
        .dots "...#.#...#.#.#.."
        .dots "..#..#...#..#..."
        .dots "..#.#...#...#..."
        .dots "...#....#..#...."
        .dots "................"
        .dots "................"
        .dots "................"

        .dots "......####......"
        .dots "....########...."
        .dots "....##.##.##...."
        .dots "...##########..."
        .dots "...##########..."
        .dots "....########...."
        .dots "....#.#..#.#...."
        .dots ".....##..##....."
        .dots ".....##..#.#...."
        .dots "....#.#..#.#...."
        .dots "....#.#.#.#....."
        .dots ".....#..#.#....."
        .dots ".....#...#......"
        .dots "....#....#......"
        .dots "................"
        .dots "................"

        .dots "................"      ; the sun
        .dots ".....######....."
        .dots "...##########..."
        .dots "..############.."
        .dots "..############.."
        .dots ".##############."
        .dots ".##############."
        .dots ".##############."
        .dots ".##############."
        .dots ".##############."
        .dots ".##############."
        .dots "..############.."
        .dots "..############.."
        .dots "...##########..."
        .dots ".....######....."
        .dots "................"

        .dots "................"      ; a splash
        .dots "......#........."
        .dots "...#......#....."
        .dots ".........#...#.."
        .dots ".#...#.........."
        .dots "...#....#..#...."
        .dots "......#.......#."
        .dots "..#..##..#..#..."
        .dots "#..#.##.##.#...."
        .dots ".#.######.##..#."
        .dots "..############.."
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"
        .dots "................"

; Something for a windy day, in six-eight.
tune:   db 9
        dw .whistle,.bass,0
.whistle
        db voice+0
        db play : dw .first
        db nG4,nA4,nB4,nD5,nB4,nG4,long+3,nA4,long+2,nA4,long+1,nD4
        db play : dw .first
        db nD5,nB4,nG4,nA4,nFs4,nD4,long+5,nG4,long+1,rest
        db play : dw .second
        db long+1,nC5,nB4,nA4,nG4,nFs4,nE4,long+3,nD4,long+2,nD4,long+1,nD4
        db play : dw .second
        db long+1,nC5,nB4,nA4,nB4,nA4,nFs4,long+5,nG4,long+1,rest
        db again : dw .whistle
.first  db long+2,nG4,long+1,nB4,long+2,nD5,long+1,nB4,long+2,nC5,long+1,nE5,long+2,nD5,long+1,nB4
        db long+1,nG4,nA4,nB4,nC5,nA4,nFs4
        db back
.second db long+2,nE5,long+1,nE5,nE5,nD5,nC5,long+2,nD5,long+1,nB4,long+3,nG4
        db long+2,nC5,long+1,nC5,nC5,nB4,nA4,long+3,nB4,nG4
        db back
.bass   db voice+1
        db play : dw .g
        db play : dw .g
        db play : dw .d
        db play : dw .g
        db play : dw .d
        db play : dw .g
        db play : dw .g
        db play : dw .d
        db play : dw .d
        db play : dw .g
        db play : dw .c
        db play : dw .g
        db play : dw .c
        db play : dw .g
        db play : dw .d
        db play : dw .d
        db play : dw .c
        db play : dw .g
        db play : dw .c
        db play : dw .g
        db play : dw .d
        db play : dw .g
        db again : dw .bass
.g      db long+2,nG2,long+1,nB3,long+2,nD3,long+1,nB3,back
.c      db long+2,nC3,long+1,nE3,long+2,nG2,long+1,nE3,back
.d      db long+2,nD3,long+1,nFs3,long+2,nA2,long+1,nFs3,back

;          wave, FM, loud, fade, to, vibrato
voices: db 0,0,11,5,6,1
        db 0,0,10,4,3,0
waves:

        include "lib/music.asm"
