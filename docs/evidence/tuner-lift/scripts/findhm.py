# findhm.py COPY: the player's CARSFX_PlayerEngine (vtable 0x78AF30), its HM (+0xC0), ctx, entry and voices
import os, sys, struct
sys.path.insert(0, os.environ.get('WINE_TOOLS', '.'))
import peek
s = peek.Session(sys.argv[1]); VT = struct.pack('<I', 0x78AF30)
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
eng = find_eng(); hm = s.u32(eng + 0xC0); ctx = s.u32(hm + 0x44)
print('eng %#x hm %#x ctx %#x' % (eng, hm, ctx))
print('entry', s.u32(ctx + 0x7C), 'rec80 %#x rec84 %#x hybrid %d' % (s.u32(ctx + 0x80), s.u32(ctx + 0x84), s.u32(ctx + 0x78)))
print('slot0 gin %#x voice %#x slot1 gin %#x voice %#x' % (s.u32(eng + 0xCC), s.u32(eng + 0xE0), s.u32(eng + 0xE8), s.u32(eng + 0xFC)))
