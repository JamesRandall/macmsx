10 REM A ROUND: three voices, each singing the same thing two bars after the last
20 REM (Frere Jacques, which has been going round since the 1700s)
30 SCREEN 0:WIDTH 40:KEY OFF:CLS
40 A$="L4CDEC":B$="L4EFG2":C$="L8GAGFL4EC":D$="L4CO3GO4C2"
50 R$="R1R1"
60 PRINT "  Frere Jacques, frere Jacques,":PRINT
70 PRINT "  Dormez-vous? Dormez-vous?":PRINT
80 PRINT "  Sonnez les matines,":PRINT
90 PRINT "  Sonnez les matines,":PRINT
100 PRINT "  Ding, dang, dong. Ding, dang, dong."
110 PLAY "T140S0M9000O4","T140V11O4","T140V10O3"
120 PLAY A$+A$,R$,R$
130 PLAY B$+B$,A$+A$,R$
140 FOR I=1 TO 3
150 PLAY C$+C$,B$+B$,"XA$;XA$;"
160 PLAY D$+D$,C$+C$,"XB$;XB$;"
170 PLAY A$+A$,D$+D$,"XC$;XC$;"
180 PLAY B$+B$,A$+A$,"L4CO2GO3C2CO2GO3C2"
190 NEXT
200 PLAY C$+C$,B$+B$,"XA$;XA$;"
210 PLAY D$+D$,C$+C$,"XB$;XB$;"
220 PLAY R$,D$+D$,"XC$;XC$;"
230 PLAY R$,R$,"L4CO2GO3C2CO2GO3C2"
