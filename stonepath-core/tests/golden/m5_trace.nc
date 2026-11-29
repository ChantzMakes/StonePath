(StonePath 0.1.0 - GRBL)
(Setup: Setup 1)
(WCS G54: stock top, front-left corner)
(Stock: 120 x 70 x 10 mm)
(Tools:)
(  T2 D3.000 flat endmill - 3 mm flat endmill [PLACEHOLDER feeds - set )
(Operations:)
(  1. Trace - T2)
G90 G94 G17
G21
G54
(Tool: T2 D3.000 flat endmill - 3 mm flat endmill [PLACEHOLDER feeds - )
(Op: Trace)
S16000 M3
G0 Z10.000
X35.000 Y25.000
Z2.000
G1 Z-0.500 F80
X45.000 Y35.000 F250
X55.000 Y25.000
X65.000 Y35.000
Z-1.000 F80
X55.000 Y25.000 F250
X45.000 Y35.000
X35.000 Y25.000
G0 Z10.000
M5
M30
