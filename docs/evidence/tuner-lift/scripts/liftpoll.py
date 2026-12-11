# liftpoll.py COPY OUT.tsv: hold Up HOLD s, release for REL s, CYCLES times; log the player's engine voices every ~3 ms:
# HM +0x7C (abk steady layers), +0x80 (accel GIN), +0x84 (decel GIN), +0x88 (a pointer: ignore), gains +0x100 (A) +0xFC (B),
# +0xF8 (recording rpm), +0xD0 (the rpm change filter); Engine +0x128 rpm, +0x130 throttle; ctx +0x44 throttle, +0x48 rpm;
# CARSFX_PlayerEngine +0x104..+0x110 (GIN voice bytes); player car +0x434 gear.
import os, sys, struct, time
sys.path.insert(0, os.environ.get('WINE_TOOLS', '.'))
import peek
s = peek.Session(sys.argv[1]); out = open(sys.argv[2], 'w', buffering=1)
HOLD = float(os.environ.get('HOLD', 7)); REL = float(os.environ.get('REL', 5)); CYC = int(os.environ.get('CYCLES', 2))
VT = struct.pack('<I', 0x78AF30)
def find_eng():
    for a in range(0x1000000, 0x7000000, 0x100000):
        try: b = s.read(a, 0x100000)
        except Exception: continue
        i = b.find(VT)
        while i >= 0:
            if i % 4 == 0:
                hm = s.u32(a + i + 0xC0)
                if 0x10000 < hm < 0x7fffffff: return a + i
            i = b.find(VT, i + 1)
eng = find_eng(); hm = s.u32(eng + 0xC0); en = s.u32(hm + 0x6C); ctx = s.u32(hm + 0x44)
print('eng %#x entry %d hybrid %d' % (eng, s.u32(ctx + 0x7C), s.u32(ctx + 0x78)))
out.write('clock\tkey\thm7c\thm80\thm84\thmb8\tgainA\tgainB\tf8\td0\te128\te130\tc44\tc48\tv104\tv108\tv10c\tv110\n')
plan = []
t = time.time() + 0.5
for _ in range(CYC):
    plan += [(t, 'down'), (t + HOLD, 'up')]; t += HOLD + REL
end = t; k = 0; key = 0
while time.time() < end:
    now = time.time()
    while k < len(plan) and plan[k][0] <= now:
        s.req(plan[k][1] + ' Up'); key = 1 if plan[k][1] == 'down' else 0; k += 1
    try:
        h = s.read(hm + 0x7C, 0x90); e = s.read(en + 0x128, 0x10); c = s.read(ctx + 0x44, 8); v = s.read(eng + 0x104, 0x10)
        clk = s.u32(0x865188)
        hv = struct.unpack_from('<4i', h, 0) + (struct.unpack_from('<f', h, 0x100 - 0x7C)[0], struct.unpack_from('<f', h, 0xFC - 0x7C)[0],
             struct.unpack_from('<f', h, 0xF8 - 0x7C)[0], struct.unpack_from('<f', h, 0xD0 - 0x7C)[0])
        ev = (struct.unpack_from('<f', e, 0)[0], struct.unpack_from('<f', e, 8)[0]) + struct.unpack('<2f', c) + struct.unpack('<4i', v)
        out.write('%d\t%d\t' % (clk, key) + '\t'.join(('%.3f' % x) if isinstance(x, float) else str(x) for x in hv + ev) + '\n')
    except Exception as ex:
        out.write('err %s\n' % ex)
    time.sleep(0.003)
s.req('up Up')
