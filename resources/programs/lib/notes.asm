; Each note's period, for the PSG and Konami's chip alike, from C1 up: eight
; octaves of twelve. (The second leaves out one more, which nobody would hear.)
periods:
        dw 3420,3229,3047,2876,2715,2562,2419,2283,2155,2034,1920,1812
        dw 1710,1614,1524,1438,1357,1281,1209,1141,1077,1017,960,906
        dw 855,807,762,719,679,641,605,571,539,508,480,453
        dw 428,404,381,360,339,320,302,285,269,254,240,226
        dw 214,202,190,180,170,160,151,143,135,127,120,113
        dw 107,101,95,90,85,80,76,71,67,64,60,57
        dw 53,50,48,45,42,40,38,36,34,32,30,28
        dw 27,25,24,22,21,20,19,18,17,16,15,14
; And for the FM chip, whose octaves are a number of their own.
fnumbers:
        dw 172,183,194,205,217,230,244,258,274,290,307,326

; Their names: nC4 is the C in the middle of a piano, and nCs4 the one sharp of it.
nC1 equ 0
nCs1 equ 1
nD1 equ 2
nDs1 equ 3
nE1 equ 4
nF1 equ 5
nFs1 equ 6
nG1 equ 7
nGs1 equ 8
nA1 equ 9
nAs1 equ 10
nB1 equ 11
nC2 equ 12
nCs2 equ 13
nD2 equ 14
nDs2 equ 15
nE2 equ 16
nF2 equ 17
nFs2 equ 18
nG2 equ 19
nGs2 equ 20
nA2 equ 21
nAs2 equ 22
nB2 equ 23
nC3 equ 24
nCs3 equ 25
nD3 equ 26
nDs3 equ 27
nE3 equ 28
nF3 equ 29
nFs3 equ 30
nG3 equ 31
nGs3 equ 32
nA3 equ 33
nAs3 equ 34
nB3 equ 35
nC4 equ 36
nCs4 equ 37
nD4 equ 38
nDs4 equ 39
nE4 equ 40
nF4 equ 41
nFs4 equ 42
nG4 equ 43
nGs4 equ 44
nA4 equ 45
nAs4 equ 46
nB4 equ 47
nC5 equ 48
nCs5 equ 49
nD5 equ 50
nDs5 equ 51
nE5 equ 52
nF5 equ 53
nFs5 equ 54
nG5 equ 55
nGs5 equ 56
nA5 equ 57
nAs5 equ 58
nB5 equ 59
nC6 equ 60
nCs6 equ 61
nD6 equ 62
nDs6 equ 63
nE6 equ 64
nF6 equ 65
nFs6 equ 66
nG6 equ 67
nGs6 equ 68
nA6 equ 69
nAs6 equ 70
nB6 equ 71
nC7 equ 72
nCs7 equ 73
nD7 equ 74
nDs7 equ 75
nE7 equ 76
nF7 equ 77
nFs7 equ 78
nG7 equ 79
nGs7 equ 80
nA7 equ 81
nAs7 equ 82
nB7 equ 83
nC8 equ 84
nCs8 equ 85
nD8 equ 86
nDs8 equ 87
nE8 equ 88
nF8 equ 89
nFs8 equ 90
nG8 equ 91
nGs8 equ 92
nA8 equ 93
nAs8 equ 94
nB8 equ 95
