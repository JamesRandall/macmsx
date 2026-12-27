; Plays a tune on whichever chip there is: the PSG's three voices, five of
; Konami's SCC, or six of MSX-MUSIC's.
;
; The program says where its memory can be, with MUSIC equ, and calls
;   music_start  with HL at a song and A the chip: 0 PSG, 1 SCC (its registers
;                already paged in), 2 MSX-MUSIC
;   music_play   sixty times a second, or fifty (it keeps time either way)
;   music_stop
;
; A song is how many frames there are to a tick, then where each voice's notes
; are, and 0. They're notes (nC4 and the rest), and
;   rest
;   long+n       how long those after it are, 1 to 63 ticks
;   voice+n      which of the program's `voices` plays them
;   play : dw x  plays what's at x, until its `back`
;   again : dw x goes on from x for ever
;
; A voice is six bytes: which of the program's `waves` it has on an SCC, which
; of MSX-MUSIC's instruments (times 16), how loud it starts, how many frames
; before it's one quieter (0 never), how quiet it gets, and 1 for vibrato.

rest    equ $60
long    equ $80
voice   equ $C0
play    equ $F0
back    equ $F1
again   equ $F2

CHIP    equ MUSIC           ; which it's on
SPEED   equ MUSIC+1         ; frames to a tick
BEAT    equ MUSIC+2         ; frames left of this one
VOICES  equ MUSIC+3         ; how many are playing
EXTRA   equ MUSIC+4         ; for leaving out one frame in six
HUSH    equ MUSIC+5         ; a PSG voice that something else is using: 1 to 3
TIME    equ MUSIC+6         ; frames so far, for the vibrato
V       equ MUSIC+8         ; what each voice is doing, 16 bytes each:
V_NEXT  equ 0               ;   where it's got to
V_WAIT  equ 2               ;   ticks until its next note
V_LONG  equ 3               ;   how long they are
V_NOTE  equ 4               ;   what it's playing, or `rest`
V_NEW   equ 5               ;   it's just begun
V_LOUD  equ 6               ;   how loud it is now
V_FADE  equ 7               ;   frames until that's less
V_VOICE equ 8               ;   which voice
V_BACK  equ 10              ;   where `back` goes
V_SIZE  equ 16
MUSIC_SIZE equ 8+6*V_SIZE

music_start:
        ld (CHIP),a
        push hl
        call music_quiet
        ld hl,V
        ld de,V+1
        ld bc,6*V_SIZE-1
        ld (hl),0
        ldir
        pop hl
        ld a,(hl)
        inc hl
        ld (SPEED),a
        ld a,1
        ld (BEAT),a
        xor a
        ld (HUSH),a
        ld (TIME),a
        ld c,a
        ld ix,V
        ld de,V_SIZE
.next   ld a,(hl)
        inc hl
        ld b,(hl)
        inc hl
        or b
        jr z,.all
        dec hl
        dec hl
        ld a,(hl)
        inc hl
        ld (ix+V_NEXT),a
        ld a,(hl)
        inc hl
        ld (ix+V_NEXT+1),a
        ld (ix+V_WAIT),1
        ld (ix+V_NOTE),rest
        add ix,de
        inc c
        jr .next
.all    ld a,(CHIP)         ; the PSG only has three
        or a
        ld a,c
        jr nz,.enough
        cp 3
        jr c,.enough
        ld a,3
.enough ld (VOICES),a
        ret

music_stop:
        xor a
        ld (VOICES),a
music_quiet:
        ld a,(CHIP)
        dec a
        jr z,.scc
        dec a
        jr z,.fm
        ld e,0
        ld a,8
        call psg
        ld a,9
        call psg
        ld a,10
        jp psg
.scc    xor a
        ld ($988F),a
        ret
.fm     ld bc,$0620         ; keys up, on all six
.up     ld a,c
        ld e,0
        call fm
        inc c
        djnz .up
        ret

music_play:
        ld a,(VOICES)
        or a
        ret z
        ld a,($002B)        ; sixty frames a second is one in six too many
        rla
        jr c,.on
        ld hl,EXTRA
        inc (hl)
        ld a,(hl)
        sub 6
        jr nz,.on
        ld (hl),a
        ret
.on     ld hl,TIME
        inc (hl)
        ld hl,BEAT
        dec (hl)
        jr nz,.sound
        ld a,(SPEED)
        ld (hl),a
        ld a,(VOICES)
        ld b,a
        ld ix,V
.tick   push bc
        dec (ix+V_WAIT)
        call z,music_read
        ld de,V_SIZE
        add ix,de
        pop bc
        djnz .tick
.sound  ld a,(VOICES)
        ld b,a
        ld c,0
        ld ix,V
.voice  push bc
        call music_fade
        ld a,(CHIP)
        or a
        jr z,.psg
        dec a
        jr z,.scc
        call music_fm
        jr .done
.scc    call music_scc
        jr .done
.psg    call music_psg
.done   ld (ix+V_NEW),0
        ld de,V_SIZE
        add ix,de
        pop bc
        inc c
        djnz .voice
        ret

; A voice's next note.
music_read:
        ld l,(ix+V_NEXT)
        ld h,(ix+V_NEXT+1)
.more   ld a,(hl)
        inc hl
        cp long
        jr c,.note
        cp voice
        jr c,.long
        cp play
        jr c,.voice
        jr z,.play
        cp back
        jr z,.back
        ld a,(hl)           ; again
        inc hl
        ld h,(hl)
        ld l,a
        jr .more
.long   and 63
        ld (ix+V_LONG),a
        jr .more
.voice  and 15
        ld (ix+V_VOICE),a
        jr .more
.play   ld e,(hl)
        inc hl
        ld d,(hl)
        inc hl
        ld (ix+V_BACK),l
        ld (ix+V_BACK+1),h
        ex de,hl
        jr .more
.back   ld l,(ix+V_BACK)
        ld h,(ix+V_BACK+1)
        jr .more
.note   ld (ix+V_NOTE),a
        ld (ix+V_NEW),1
        ld (ix+V_NEXT),l
        ld (ix+V_NEXT+1),h
        ld a,(ix+V_LONG)
        ld (ix+V_WAIT),a
        call music_voice
        inc hl
        inc hl
        ld a,(hl)
        ld (ix+V_LOUD),a
        inc hl
        ld a,(hl)
        ld (ix+V_FADE),a
        ret
; HL is where its voice is described.
music_voice:
        ld a,(ix+V_VOICE)
        add a,a
        ld l,a
        add a,a
        add a,l
        ld l,a
        ld h,0
        ld de,voices
        add hl,de
        ret

music_fade:
        call music_voice
        ld de,3
        add hl,de
        ld a,(hl)
        or a
        ret z
        dec (ix+V_FADE)
        ret nz
        ld (ix+V_FADE),a
        inc hl
        ld a,(ix+V_LOUD)
        cp (hl)
        ret z
        dec (ix+V_LOUD)
        ret

; DE is the period of a voice's note, with its vibrato.
music_period:
        ld l,(ix+V_NOTE)
        ld h,0
        add hl,hl
        ld de,periods
        add hl,de
        ld e,(hl)
        inc hl
        ld d,(hl)
        push de
        call music_voice
        ld de,5
        add hl,de
        ld a,(hl)
        pop de
        or a
        ret z
        ld a,(TIME)         ; up and down again, every eight
        bit 2,a
        ret z
        bit 3,a
        jr z,.up
        dec de
        ret
.up     inc de
        ret

music_psg:
        ld a,(HUSH)
        dec a
        cp c
        ret z
        ld a,(ix+V_NOTE)
        cp rest
        ld e,0
        jr z,.loud
        call music_period
        ld a,c
        add a,a
        call psg
        inc a
        ld e,d
        call psg
        ld e,(ix+V_LOUD)
.loud   ld a,c
        add a,8
        ; and on
; Puts E in the PSG's register A.
psg:    out ($A0),a
        push af
        ld a,e
        out ($A1),a
        pop af
        ret

music_scc:
        ld b,0
        ld a,(ix+V_NOTE)
        cp rest
        ld e,0
        jr z,.loud
        call music_period
        dec de
        ld hl,$9880
        add hl,bc
        add hl,bc
        ld (hl),e
        inc hl
        ld (hl),d
        ld a,(ix+V_NEW)
        or a
        call nz,music_wave
        ld e,(ix+V_LOUD)
.loud   ld hl,$988A
        add hl,bc
        ld (hl),e
        ld a,31
        ld ($988F),a
        ret
; Gives the voice its shape: 32 of them. (The fifth has the fourth's.)
music_wave:
        ld a,c
        cp 4
        ret z
        push bc
        rrca
        rrca
        rrca
        ld e,a
        ld d,$98
        push de
        call music_voice
        ld l,(hl)
        ld h,0
        add hl,hl
        add hl,hl
        add hl,hl
        add hl,hl
        add hl,hl
        ld de,waves
        add hl,de
        pop de
        ld bc,32
        ldir
        pop bc
        ret

music_fm:
        ld a,(ix+V_NOTE)
        cp rest
        jr nz,.on
        ld a,$20
        add a,c
        ld e,0
        jr fm
.on     call music_voice    ; how loud, and what it is
        inc hl
        ld a,15
        sub (ix+V_LOUD)
        or (hl)
        ld e,a
        ld a,$30
        add a,c
        call fm
        ld a,(ix+V_NEW)
        or a
        ret z
        ld a,$20            ; lift the key, before pressing it again
        add a,c
        ld e,0
        call fm
        ld a,(ix+V_NOTE)
        ld b,0
.octave sub 12
        jr c,.found
        inc b
        jr .octave
.found  add a,12
        add a,a
        ld e,a
        ld d,0
        ld hl,fnumbers
        add hl,de
        ld e,(hl)
        inc hl
        ld a,$10
        add a,c
        call fm
        ld a,b
        inc a               ; (its octaves start one lower)
        add a,a
        or (hl)
        or $10
        ld e,a
        ld a,$20
        add a,c
        ; and on
; Puts E in the FM chip's register A, and waits for it to notice.
fm:     out ($7C),a
        push af
        ld a,e
        out ($7D),a
        ld a,4
.wait   dec a
        jr nz,.wait
        pop af
        ret

; Is there MSX-MUSIC? Carry's set if so, and it's listening.
fm_find:
        ld hl,$FCC1         ; every slot, and what's inside each
        ld b,4
        ld c,0
.slot   push bc
        push hl
        ld a,(hl)
        and $80
        or c
        ld c,a
.inner  call .look
        jr c,.found
        bit 7,c
        jr z,.no
        ld a,c
        add a,4
        ld c,a
        bit 4,a
        jr z,.inner
.no     pop hl
        pop bc
        inc hl
        inc c
        djnz .slot
        or a
        ret
.found  pop hl
        pop bc
        scf
        ret
.look   ld hl,$401C
        ld de,.opll
        ld b,4
.letter push bc
        push de
        ld a,c
        push hl
        call RDSLT
        pop hl
        pop de
        pop bc
        ex de,hl
        cp (hl)
        ex de,hl
        scf
        ccf
        ret nz
        inc hl
        inc de
        djnz .letter
        push bc             ; one that's on a cartridge has to be asked to listen
        ld a,c
        ld hl,$7FF6
        push hl
        call RDSLT
        pop hl
        or 1
        ld e,a
        pop bc
        push bc
        ld a,c
        call WRSLT
        pop bc
        scf
        ret
.opll   db "OPLL"

        include "notes.asm"
