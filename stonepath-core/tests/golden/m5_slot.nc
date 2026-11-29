(StonePath 0.1.0 - GRBL)
(Setup: Setup 1)
(WCS G54: stock top, front-left corner)
(Stock: 120 x 70 x 10 mm)
(Tools:)
(  T1 D6.000 flat endmill - 6 mm flat endmill [PLACEHOLDER feeds - set )
(Operations:)
(  1. Slot - T1)
G90 G94 G17
G21
G54
(Tool: T1 D6.000 flat endmill - 6 mm flat endmill [PLACEHOLDER feeds - )
(Op: Slot)
S10000 M3
G0 Z10.000
X35.000 Y10.000
Z2.000
G1 Z-1.000 F100
X65.000 F300
Z-2.000 F100
X35.000 F300
Z-3.000 F100
X65.000 F300
G0 Z10.000
M5
M30
